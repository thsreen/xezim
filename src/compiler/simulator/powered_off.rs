//! Runs with power intent (IEEE 1801): the two-state switch, blocks whose
//! domain is powered off, and memories powered down as a whole.

use super::*;

/// Whether an edge block's whole output is forced to x (see
/// `edge_block_powered_off`), as decided for the current overrides.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum PoweredOff {
    #[default]
    Unknown,
    No,
    Yes,
}

/// Whether `module` was elaborated with power intent: the UPF files are
/// configured in this process, or an earlier one put the glue in the design.
pub(super) fn has_power_intent(module: &ElaboratedModule) -> bool {
    xezim_core::upf::upf_configured()
        || module.signals.keys().any(|name| {
            let leaf = name.rsplit('.').next().unwrap_or(name);
            leaf.starts_with("upf_pd__") || leaf.starts_with("__upf_")
        })
}

/// A `force` of the power intent, as it was made. `bits` is the first bit and
/// the width of one on a part of the signal.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct PowerForce {
    lvalue: Expression,
    rvalue: Expression,
    bits: Option<(u32, u32)>,
}

impl PowerForce {
    /// Whether the force is on a part of the signal that `bits` covers.
    fn within(&self, bits: (u32, u32)) -> bool {
        self.bits
            .is_some_and(|(lo, w)| lo >= bits.0 && lo + w <= bits.0 + bits.1)
    }
}

/// Forces the power intent holds on signals below those of the testbench
/// (`Simulator::power_forces`): IEEE 1801-2024 §4.4 corrupts what an off
/// domain drives for as long as it is off, so the `release` of a testbench
/// `force` must not leave the forced value, or let the drivers through.
impl Simulator {
    /// Record a `force` of the power intent, in place of its earlier ones on
    /// the same bits.
    pub(super) fn record_power_force(
        &mut self,
        name: Option<&str>,
        id: Option<usize>,
        bits: Option<(u32, u32)>,
        lvalue: &Expression,
        rvalue: &Expression,
    ) {
        self.forget_power_force(name, id, bits);
        if let Some(id) = id
            && is_packed_id(id)
            && matches!(rvalue.kind, ExprKind::Number(_))
            && self.eval_expr(rvalue).uniform_bit() == Some(LogicBit::X)
        {
            self.power_cells.insert(id);
            return;
        }
        let force = PowerForce {
            lvalue: lvalue.clone(),
            rvalue: rvalue.clone(),
            bits,
        };
        if let Some(id) = id {
            self.power_forces.entry(id).or_default().push(force);
        } else if let Some(name) = name {
            self.power_forced_names.insert(name.to_owned(), force);
        }
    }

    /// The power intent releases `bits`, or all, of a signal.
    pub(super) fn forget_power_force(
        &mut self,
        name: Option<&str>,
        id: Option<usize>,
        bits: Option<(u32, u32)>,
    ) {
        match (id, bits) {
            (Some(id), None) => {
                self.power_forces.remove(&id);
                self.power_cells.remove(&id);
            }
            (Some(id), Some(bits)) => {
                let width = self.signal_widths.get(id).map_or(0, |&w| w as u32);
                if let Some(forces) = self.power_forces.get_mut(&id) {
                    forces.retain(|f| {
                        let whole = f.bits.is_none() && bits.0 == 0 && bits.1 >= width;
                        !(whole || f.within(bits))
                    });
                    if forces.is_empty() {
                        self.power_forces.remove(&id);
                    }
                }
            }
            (None, _) => {
                if let Some(name) = name {
                    self.power_forced_names.remove(name);
                }
            }
        }
    }

    /// Whether the power intent has a force on the whole of signal `id`.
    pub(super) fn power_forces_whole(&self, id: Option<usize>) -> bool {
        id.is_some_and(|id| {
            self.power_cell_off(id)
                || self
                    .power_forces
                    .get(&id)
                    .is_some_and(|forces| forces.iter().any(|f| f.bits.is_none()))
        })
    }

    /// Whether the power intent holds packed-arena cell `id` at x.
    fn power_cell_off(&self, id: usize) -> bool {
        is_packed_id(id)
            && (self.power_cells.contains(&id) || self.power_arrays.contains(&packed_seg_idx(id)))
    }

    /// Put the power intent's force of the whole of `name` or `id` back in
    /// place of the one being released. False when there is none.
    pub(super) fn resume_power_force(&mut self, name: &str, id: Option<usize>) -> bool {
        if let Some(id) = id.filter(|&id| self.power_cell_off(id)) {
            self.remove_active_force_expr(name);
            let x = Value::all_x(self.packed.width(id));
            self.force_active_ids.insert(id);
            self.packed.force_value(id, &x);
            self.table_modified = true;
            self.note_packed_seg_dirty(id);
            self.dirty_any = true;
            return true;
        }
        if !self.power_forces_whole(id) && !self.power_forced_names.contains_key(name) {
            return false;
        }
        let forces = match id {
            Some(id) => self.power_forces.get(&id).cloned().unwrap_or_default(),
            None => self.power_forced_names.get(name).cloned().into_iter().collect(),
        };
        self.run_power_forces(&forces);
        true
    }

    /// The same for its forces on parts of `id`, whose force is lifted.
    pub(super) fn resume_partial_power_forces(&mut self, id: usize) {
        if let Some(forces) = self.power_forces.get(&id).cloned() {
            self.run_power_forces(&forces);
        }
    }

    fn run_power_forces(&mut self, forces: &[PowerForce]) {
        for PowerForce { lvalue, rvalue, .. } in forces {
            let force = ProceduralContinuous::Force {
                lvalue: lvalue.clone(),
                rvalue: rvalue.clone(),
            };
            let force = Statement::new(StatementKind::ProceduralContinuous(force), lvalue.span);
            // The glue is in the top module.
            self.in_root_scope(|sim| {
                sim.power_own = true;
                sim.exec_statement(&force);
            });
        }
    }

    /// Put the power intent's forces on `bits` of signal `id`, whose lvalue
    /// is `base`, back in place of those released; the other bits keep what
    /// is forced on them.
    pub(super) fn resume_power_force_bits(
        &mut self,
        id: usize,
        base: &Expression,
        bits: (u32, u32),
    ) {
        let width = self.signal_widths[id] as u32;
        for force in self.power_forces.get(&id).cloned().unwrap_or_default() {
            let (first, count) = force.bits.unwrap_or((0, width));
            let lo = first.max(bits.0);
            let hi = (first + count).min(bits.0 + bits.1);
            if lo >= hi {
                continue;
            }
            let value = self.in_root_scope(|sim| sim.eval_expr(&force.rvalue)).resize(count);
            let mut part = Value::new(hi - lo);
            part.copy_bits_from(0, &value, (lo - first) as usize, (hi - lo) as usize);
            let literal = Self::bits_literal(&part, base.span);
            self.force_partial((id, base.clone(), lo, hi - lo), &literal, None, Some(part));
        }
    }

    /// After a release from C of signal `id`, or of bits `slice` of it, which
    /// also lifted the forces on its net's other names (§23.3.3.7).
    pub(super) fn resume_net_power_forces(&mut self, id: usize, slice: Option<(u32, u32)>) {
        if self.power_forces.is_empty() {
            return;
        }
        let peers = vpi_api::port_net_peers(self, id);
        let mut ids = peers.as_deref().unwrap_or_default().to_vec();
        if !ids.contains(&id) {
            ids.push(id);
        }
        for id in ids {
            match slice {
                _ if !self.power_forces.contains_key(&id) => {}
                Some(bits) if let Some(base) = self.rooted_base(id) => {
                    self.in_root_scope(|sim| sim.resume_power_force_bits(id, &base, bits));
                }
                _ => self.resume_partial_power_forces(id),
            }
        }
    }

    /// Run a block's lowered stream in a run with UPF. The two-state executor
    /// holds no x and has to notice each one in time; a powered-off domain is
    /// all x (IEEE 1801-2024 §4.4), so with power intent it is never tried.
    /// The x-plane executor keeps the x/z bits of every value next to its
    /// value bits and runs the streams it carries (`tsx`). False, with
    /// nothing changed, when the four-state VM has to run the block.
    #[inline]
    pub(super) fn exec_with_x_planes(
        &mut self,
        insns: &[super::bytecode::TsInsn],
        num_regs: u32,
        tsx: bool,
    ) -> bool {
        if !(tsx && self.tsx_on) {
            return false;
        }
        let save_base = self.ts_save_list.len();
        if self.exec_two_state_x(insns, num_regs) {
            self.ts_save_list.truncate(save_base);
            self.prof_tsx_evals += 1;
            return true;
        }
        self.ts_restore_saved(save_base);
        false
    }

    /// Whether some edge block may be powered off. A run that counts
    /// executed statements, traces blocks or reports x reads wants every
    /// block run.
    #[inline]
    pub(super) fn may_skip_powered_off(&self) -> bool {
        self.upf_run
            && !(self.forced_signals.is_empty() && !self.packed.any_forced())
            && !self.warn_x
            && self.code_cov.is_none()
            && self.trace_always.is_none()
    }

    /// Whether running edge block `bi` can change nothing: everything it
    /// writes is forced to x by a powered-off domain (IEEE 1801-2024 §4.4),
    /// so every write would be dropped (IEEE 1800-2023 §10.6.2), and it has
    /// no other effect. The answer is kept until an override changes.
    pub(super) fn edge_block_powered_off(&mut self, bi: usize) -> bool {
        let now = (self.override_stmts, self.force_value_gen);
        if now != self.powered_off_seen || self.powered_off_blocks.len() <= bi {
            self.powered_off_seen = now;
            self.powered_off_blocks.clear();
            self.powered_off_blocks
                .resize(self.edge_blocks.len().max(bi + 1), PoweredOff::Unknown);
        }
        if self.powered_off_blocks[bi] == PoweredOff::Unknown {
            let block = self.compiled_edge_blocks.get(bi).and_then(Option::as_ref);
            self.powered_off_blocks[bi] = if block.is_some_and(|cb| self.block_powered_off(cb)) {
                PoweredOff::Yes
            } else {
                PoweredOff::No
            };
        }
        let off = self.powered_off_blocks[bi] == PoweredOff::Yes;
        self.powered_off_skips += u64::from(off);
        off
    }

    fn block_powered_off(&self, cb: &super::bytecode::CompiledBlock) -> bool {
        use super::bytecode::{ArrayOperand, Insn};
        let array = |a: &ArrayOperand| match a {
            ArrayOperand::Dense {
                first_id, lo, hi, ..
            } => {
                let first = *first_id;
                if is_packed_id(first) {
                    self.packed.segment_corrupt(first)
                } else {
                    (first..=first + (hi - lo).max(0) as usize).all(|id| self.forced_to_x(id))
                }
            }
            ArrayOperand::Named(_) => false,
        };
        let mut writes = false;
        let all_off = cb.instructions.iter().all(|insn| {
            let off = match insn {
                Insn::NbaAssign(id, ..)
                | Insn::NbaAssignBitDyn(id, ..)
                | Insn::BlockingAssign(id, ..)
                | Insn::BlockingAssignBitDyn(id, ..) => self.forced_to_x(*id as usize),
                Insn::NbaAssignRange(d) => self.forced_to_x(d.signal_id as usize),
                Insn::NbaAssignRangeDyn(d) => self.forced_to_x(d.signal_id as usize),
                Insn::BlockingAssignRange(d) => self.forced_to_x(d.signal_id as usize),
                Insn::BlockingAssignRangeDyn(d) => self.forced_to_x(d.signal_id as usize),
                Insn::NbaAssignConst(d) => self.forced_to_x(d.signal_id as usize),
                Insn::NbaAssignArrayRead(d) => self.forced_to_x(d.dst_sig as usize),
                Insn::NbaAssignArray(d) => array(&d.array),
                Insn::BlockingAssignArray(d) => array(&d.array),
                Insn::NbaAssignArrayRange(d) => array(&d.array),
                Insn::BlockingAssignArrayRange(d) => array(&d.array),
                // Only registers of the block and its own control flow. Any
                // instruction not listed counts as having an effect.
                Insn::LoadConst(..)
                | Insn::LoadSignal(..)
                | Insn::LoadSignalSigned(..)
                | Insn::LoadSignalRange(..)
                | Insn::LoadSignalRangeDyn(..)
                | Insn::LoadSignalBit(..)
                | Insn::LoadArrayElem(..)
                | Insn::Resize(..)
                | Insn::MoveResize(..)
                | Insn::Move(..)
                | Insn::SetSigned(..)
                | Insn::ClearSigned(..)
                | Insn::DropXz(..)
                | Insn::Add(..)
                | Insn::Sub(..)
                | Insn::Mul(..)
                | Insn::Div(..)
                | Insn::Mod(..)
                | Insn::Pow(..)
                | Insn::BitAnd(..)
                | Insn::BitOr(..)
                | Insn::BitXor(..)
                | Insn::BitXnor(..)
                | Insn::BitNot(..)
                | Insn::LogAnd(..)
                | Insn::LogOr(..)
                | Insn::LogNot(..)
                | Insn::Negate(..)
                | Insn::ReduceAnd(..)
                | Insn::ReduceOr(..)
                | Insn::ReduceXor(..)
                | Insn::Eq(..)
                | Insn::Neq(..)
                | Insn::CaseEq(..)
                | Insn::CasezEq(..)
                | Insn::CasexEq(..)
                | Insn::InsideEq(..)
                | Insn::Lt(..)
                | Insn::Leq(..)
                | Insn::Gt(..)
                | Insn::Geq(..)
                | Insn::Shl(..)
                | Insn::Shr(..)
                | Insn::AShr(..)
                | Insn::BinOpConst(..)
                | Insn::BinOpConstAdd2(..)
                | Insn::BitSelect(..)
                | Insn::BitSelectConst(..)
                | Insn::RangeSelect(..)
                | Insn::RangeSelectW(..)
                | Insn::RangeSelectConst(..)
                | Insn::Concat(..)
                | Insn::Replicate(..)
                | Insn::BitQuery(..)
                | Insn::Select(..)
                | Insn::CaseLut(..)
                | Insn::CaseJump(..)
                | Insn::CaseMaskJump(..)
                | Insn::CmpBranch(..)
                | Insn::CmpBranchConst(..)
                | Insn::BranchIfFalse(..)
                | Insn::BranchUnlessZero(..)
                | Insn::BranchIfSignalFalse(..)
                | Insn::Jump(..)
                | Insn::Nop => return true,
                _ => false,
            };
            writes = true;
            off
        });
        all_off && writes
    }

    /// Whether the whole of signal `id` is under a `force` that holds x, or
    /// the 0 a two-state variable takes for it (IEEE 1800-2023 §6.11). A
    /// `force` to a known value (isolation, retention) does not count.
    fn forced_to_x(&self, id: usize) -> bool {
        self.force_active_ids.contains(&id)
            && !self.partial_forces.contains_key(&id)
            && self.forced_signals.get(&id).is_some_and(|v| {
                let two_state = self.signal_two_state.get(id).copied().unwrap_or(false);
                match v.uniform_bit() {
                    Some(LogicBit::X) => true,
                    Some(LogicBit::Zero) => two_state,
                    _ => false,
                }
            })
    }

    /// `UPF_ARRAY_FUNCTION`: do the glue's operation for a whole memory at
    /// once. A loop over a memory of a million words ran a `force` for every
    /// one of them at each power-down. False when it has to be that loop:
    /// the array is not in the packed arena, one of its elements has an
    /// override of its own, or someone watches the elements.
    pub(super) fn upf_array(&mut self, args: &[Expression]) -> bool {
        let [operation, array] = args else {
            return false;
        };
        let Some(first) = self.packed_array_first_id(array) else {
            return false;
        };
        let seg = packed_seg_idx(first);
        let in_array = |id: &usize| is_packed_id(*id) && packed_seg_idx(*id) == seg;
        if self.vpi_cb_mask != 0 || self.proc_assign_signals.keys().any(in_array) {
            return false;
        }
        match self.eval_expr(operation).to_u64() {
            Some(0) => {
                if !self.packed.corrupt_segment(first) {
                    return false;
                }
                self.power_arrays.insert(seg);
                self.override_stmts += 1;
                self.table_modified = true;
                self.note_packed_seg_dirty(first);
                self.settle_after_proc_write();
                true
            }
            Some(1) => {
                self.power_arrays.remove(&seg);
                if !self.packed.restore_segment(first) {
                    return false;
                }
                self.override_stmts += 1;
                // As after the release of an element (`release_override`).
                self.invalidate_edge_blocks_for_release(Some(first));
                self.dirty_any = true;
                true
            }
            Some(2) => {
                // A block that writes elements lists the ones it writes.
                if self.settling || self.comb_entries.is_empty() {
                    return false;
                }
                self.comb_writers_of(first);
                let written = self
                    .comb_writer_index
                    .as_ref()
                    .is_some_and(|(_, index)| index.keys().any(in_array));
                !written
            }
            _ => false,
        }
    }

    /// The id of the first element of the memory `array` names, when it is in
    /// the packed arena.
    fn packed_array_first_id(&self, array: &Expression) -> Option<usize> {
        let (name, _) = self.resolve_any_memory_name(array)?;
        let one = self.array_first_id.get(name.as_str()).map(|a| a.0);
        let first = one.or_else(|| self.array_nd_first_id.get(name.as_str()).map(|a| a.0))?;
        is_packed_id(first).then_some(first)
    }

    /// §10.6.2: a statement is about to override, or lift the override of,
    /// element `id` alone. When its memory is powered down as a whole, turn
    /// that into a `force` of each element first.
    pub(super) fn split_powered_down_array(&mut self, id: usize) {
        if is_packed_id(id) {
            let ids = self.packed.split_corrupt_segment(id);
            self.force_active_ids.extend(ids);
        }
    }
}
