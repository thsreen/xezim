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

impl Simulator {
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
                self.override_stmts += 1;
                self.table_modified = true;
                self.note_packed_seg_dirty(first);
                self.settle_after_proc_write();
                true
            }
            Some(1) => {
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
