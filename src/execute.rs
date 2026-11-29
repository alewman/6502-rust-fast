// SPDX-License-Identifier: MIT
//! (fast) The one-level dispatch: one match on the opcode, each arm the
//! addressing mode's cycles and then the handler, as `dispatch.rs`'s table
//! and two matches make them. Written by `scripts/gen_execute.py` from
//! `OPCODES`; do not edit by hand.

use crate::core::{Bus, Mos6502};

impl<T: Bus> Mos6502<T> {
    /// Run the instruction whose opcode has just been fetched; return its cycles.
    #[inline]
    pub(crate) fn execute_opcode(&mut self, opcode: u8) -> u32 {
        match opcode {
            0x00 => {
                self.op_brk();
                7
            }
            0x01 => {
                let address = self.ea_izx();
                self.op_ora(address);
                6
            }
            0x02 => {
                self.op_jam();
                11
            }
            0x03 => {
                let address = self.ea_izx();
                self.op_slo(address);
                8
            }
            0x04 => {
                let address = self.ea_zp();
                self.op_nop_read(address);
                3
            }
            0x05 => {
                let address = self.ea_zp();
                self.op_ora(address);
                3
            }
            0x06 => {
                let address = self.ea_zp();
                self.op_asl(address);
                5
            }
            0x07 => {
                let address = self.ea_zp();
                self.op_slo(address);
                5
            }
            0x08 => {
                self.op_php();
                3
            }
            0x09 => {
                let address = self.ea_imm();
                self.op_ora(address);
                2
            }
            0x0A => {
                self.op_asl_a();
                2
            }
            0x0B => {
                let address = self.ea_imm();
                self.op_anc(address);
                2
            }
            0x0C => {
                let address = self.ea_abs();
                self.op_nop_read(address);
                4
            }
            0x0D => {
                let address = self.ea_abs();
                self.op_ora(address);
                4
            }
            0x0E => {
                let address = self.ea_abs();
                self.op_asl(address);
                6
            }
            0x0F => {
                let address = self.ea_abs();
                self.op_slo(address);
                6
            }
            0x10 => {
                self.op_bpl();
                2 + self.take_extra()
            }
            0x11 => {
                let address = self.ea_izy();
                self.op_ora(address);
                5 + self.take_extra()
            }
            0x12 => {
                self.op_jam();
                11
            }
            0x13 => {
                let address = self.ea_izy_w();
                self.op_slo(address);
                8
            }
            0x14 => {
                let address = self.ea_zpx();
                self.op_nop_read(address);
                4
            }
            0x15 => {
                let address = self.ea_zpx();
                self.op_ora(address);
                4
            }
            0x16 => {
                let address = self.ea_zpx();
                self.op_asl(address);
                6
            }
            0x17 => {
                let address = self.ea_zpx();
                self.op_slo(address);
                6
            }
            0x18 => {
                self.op_clc();
                2
            }
            0x19 => {
                let address = self.ea_aby();
                self.op_ora(address);
                4 + self.take_extra()
            }
            0x1A => {
                self.op_nop();
                2
            }
            0x1B => {
                let address = self.ea_aby_w();
                self.op_slo(address);
                7
            }
            0x1C => {
                let address = self.ea_abx();
                self.op_nop_read(address);
                4 + self.take_extra()
            }
            0x1D => {
                let address = self.ea_abx();
                self.op_ora(address);
                4 + self.take_extra()
            }
            0x1E => {
                let address = self.ea_abx_w();
                self.op_asl(address);
                7
            }
            0x1F => {
                let address = self.ea_abx_w();
                self.op_slo(address);
                7
            }
            0x20 => {
                self.op_jsr();
                6
            }
            0x21 => {
                let address = self.ea_izx();
                self.op_and(address);
                6
            }
            0x22 => {
                self.op_jam();
                11
            }
            0x23 => {
                let address = self.ea_izx();
                self.op_rla(address);
                8
            }
            0x24 => {
                let address = self.ea_zp();
                self.op_bit(address);
                3
            }
            0x25 => {
                let address = self.ea_zp();
                self.op_and(address);
                3
            }
            0x26 => {
                let address = self.ea_zp();
                self.op_rol(address);
                5
            }
            0x27 => {
                let address = self.ea_zp();
                self.op_rla(address);
                5
            }
            0x28 => {
                self.op_plp();
                4
            }
            0x29 => {
                let address = self.ea_imm();
                self.op_and(address);
                2
            }
            0x2A => {
                self.op_rol_a();
                2
            }
            0x2B => {
                let address = self.ea_imm();
                self.op_anc(address);
                2
            }
            0x2C => {
                let address = self.ea_abs();
                self.op_bit(address);
                4
            }
            0x2D => {
                let address = self.ea_abs();
                self.op_and(address);
                4
            }
            0x2E => {
                let address = self.ea_abs();
                self.op_rol(address);
                6
            }
            0x2F => {
                let address = self.ea_abs();
                self.op_rla(address);
                6
            }
            0x30 => {
                self.op_bmi();
                2 + self.take_extra()
            }
            0x31 => {
                let address = self.ea_izy();
                self.op_and(address);
                5 + self.take_extra()
            }
            0x32 => {
                self.op_jam();
                11
            }
            0x33 => {
                let address = self.ea_izy_w();
                self.op_rla(address);
                8
            }
            0x34 => {
                let address = self.ea_zpx();
                self.op_nop_read(address);
                4
            }
            0x35 => {
                let address = self.ea_zpx();
                self.op_and(address);
                4
            }
            0x36 => {
                let address = self.ea_zpx();
                self.op_rol(address);
                6
            }
            0x37 => {
                let address = self.ea_zpx();
                self.op_rla(address);
                6
            }
            0x38 => {
                self.op_sec();
                2
            }
            0x39 => {
                let address = self.ea_aby();
                self.op_and(address);
                4 + self.take_extra()
            }
            0x3A => {
                self.op_nop();
                2
            }
            0x3B => {
                let address = self.ea_aby_w();
                self.op_rla(address);
                7
            }
            0x3C => {
                let address = self.ea_abx();
                self.op_nop_read(address);
                4 + self.take_extra()
            }
            0x3D => {
                let address = self.ea_abx();
                self.op_and(address);
                4 + self.take_extra()
            }
            0x3E => {
                let address = self.ea_abx_w();
                self.op_rol(address);
                7
            }
            0x3F => {
                let address = self.ea_abx_w();
                self.op_rla(address);
                7
            }
            0x40 => {
                self.op_rti();
                6
            }
            0x41 => {
                let address = self.ea_izx();
                self.op_eor(address);
                6
            }
            0x42 => {
                self.op_jam();
                11
            }
            0x43 => {
                let address = self.ea_izx();
                self.op_sre(address);
                8
            }
            0x44 => {
                let address = self.ea_zp();
                self.op_nop_read(address);
                3
            }
            0x45 => {
                let address = self.ea_zp();
                self.op_eor(address);
                3
            }
            0x46 => {
                let address = self.ea_zp();
                self.op_lsr(address);
                5
            }
            0x47 => {
                let address = self.ea_zp();
                self.op_sre(address);
                5
            }
            0x48 => {
                self.op_pha();
                3
            }
            0x49 => {
                let address = self.ea_imm();
                self.op_eor(address);
                2
            }
            0x4A => {
                self.op_lsr_a();
                2
            }
            0x4B => {
                let address = self.ea_imm();
                self.op_alr(address);
                2
            }
            0x4C => {
                self.op_jmp();
                3
            }
            0x4D => {
                let address = self.ea_abs();
                self.op_eor(address);
                4
            }
            0x4E => {
                let address = self.ea_abs();
                self.op_lsr(address);
                6
            }
            0x4F => {
                let address = self.ea_abs();
                self.op_sre(address);
                6
            }
            0x50 => {
                self.op_bvc();
                2 + self.take_extra()
            }
            0x51 => {
                let address = self.ea_izy();
                self.op_eor(address);
                5 + self.take_extra()
            }
            0x52 => {
                self.op_jam();
                11
            }
            0x53 => {
                let address = self.ea_izy_w();
                self.op_sre(address);
                8
            }
            0x54 => {
                let address = self.ea_zpx();
                self.op_nop_read(address);
                4
            }
            0x55 => {
                let address = self.ea_zpx();
                self.op_eor(address);
                4
            }
            0x56 => {
                let address = self.ea_zpx();
                self.op_lsr(address);
                6
            }
            0x57 => {
                let address = self.ea_zpx();
                self.op_sre(address);
                6
            }
            0x58 => {
                self.op_cli();
                2
            }
            0x59 => {
                let address = self.ea_aby();
                self.op_eor(address);
                4 + self.take_extra()
            }
            0x5A => {
                self.op_nop();
                2
            }
            0x5B => {
                let address = self.ea_aby_w();
                self.op_sre(address);
                7
            }
            0x5C => {
                let address = self.ea_abx();
                self.op_nop_read(address);
                4 + self.take_extra()
            }
            0x5D => {
                let address = self.ea_abx();
                self.op_eor(address);
                4 + self.take_extra()
            }
            0x5E => {
                let address = self.ea_abx_w();
                self.op_lsr(address);
                7
            }
            0x5F => {
                let address = self.ea_abx_w();
                self.op_sre(address);
                7
            }
            0x60 => {
                self.op_rts();
                6
            }
            0x61 => {
                let address = self.ea_izx();
                self.op_adc(address);
                6
            }
            0x62 => {
                self.op_jam();
                11
            }
            0x63 => {
                let address = self.ea_izx();
                self.op_rra(address);
                8
            }
            0x64 => {
                let address = self.ea_zp();
                self.op_nop_read(address);
                3
            }
            0x65 => {
                let address = self.ea_zp();
                self.op_adc(address);
                3
            }
            0x66 => {
                let address = self.ea_zp();
                self.op_ror(address);
                5
            }
            0x67 => {
                let address = self.ea_zp();
                self.op_rra(address);
                5
            }
            0x68 => {
                self.op_pla();
                4
            }
            0x69 => {
                let address = self.ea_imm();
                self.op_adc(address);
                2
            }
            0x6A => {
                self.op_ror_a();
                2
            }
            0x6B => {
                let address = self.ea_imm();
                self.op_arr(address);
                2
            }
            0x6C => {
                self.op_jmp_ind();
                5
            }
            0x6D => {
                let address = self.ea_abs();
                self.op_adc(address);
                4
            }
            0x6E => {
                let address = self.ea_abs();
                self.op_ror(address);
                6
            }
            0x6F => {
                let address = self.ea_abs();
                self.op_rra(address);
                6
            }
            0x70 => {
                self.op_bvs();
                2 + self.take_extra()
            }
            0x71 => {
                let address = self.ea_izy();
                self.op_adc(address);
                5 + self.take_extra()
            }
            0x72 => {
                self.op_jam();
                11
            }
            0x73 => {
                let address = self.ea_izy_w();
                self.op_rra(address);
                8
            }
            0x74 => {
                let address = self.ea_zpx();
                self.op_nop_read(address);
                4
            }
            0x75 => {
                let address = self.ea_zpx();
                self.op_adc(address);
                4
            }
            0x76 => {
                let address = self.ea_zpx();
                self.op_ror(address);
                6
            }
            0x77 => {
                let address = self.ea_zpx();
                self.op_rra(address);
                6
            }
            0x78 => {
                self.op_sei();
                2
            }
            0x79 => {
                let address = self.ea_aby();
                self.op_adc(address);
                4 + self.take_extra()
            }
            0x7A => {
                self.op_nop();
                2
            }
            0x7B => {
                let address = self.ea_aby_w();
                self.op_rra(address);
                7
            }
            0x7C => {
                let address = self.ea_abx();
                self.op_nop_read(address);
                4 + self.take_extra()
            }
            0x7D => {
                let address = self.ea_abx();
                self.op_adc(address);
                4 + self.take_extra()
            }
            0x7E => {
                let address = self.ea_abx_w();
                self.op_ror(address);
                7
            }
            0x7F => {
                let address = self.ea_abx_w();
                self.op_rra(address);
                7
            }
            0x80 => {
                let address = self.ea_imm();
                self.op_nop_read(address);
                2
            }
            0x81 => {
                let address = self.ea_izx();
                self.op_sta(address);
                6
            }
            0x82 => {
                let address = self.ea_imm();
                self.op_nop_read(address);
                2
            }
            0x83 => {
                let address = self.ea_izx();
                self.op_sax(address);
                6
            }
            0x84 => {
                let address = self.ea_zp();
                self.op_sty(address);
                3
            }
            0x85 => {
                let address = self.ea_zp();
                self.op_sta(address);
                3
            }
            0x86 => {
                let address = self.ea_zp();
                self.op_stx(address);
                3
            }
            0x87 => {
                let address = self.ea_zp();
                self.op_sax(address);
                3
            }
            0x88 => {
                self.op_dey();
                2
            }
            0x89 => {
                let address = self.ea_imm();
                self.op_nop_read(address);
                2
            }
            0x8A => {
                self.op_txa();
                2
            }
            0x8B => {
                let address = self.ea_imm();
                self.op_ane(address);
                2
            }
            0x8C => {
                let address = self.ea_abs();
                self.op_sty(address);
                4
            }
            0x8D => {
                let address = self.ea_abs();
                self.op_sta(address);
                4
            }
            0x8E => {
                let address = self.ea_abs();
                self.op_stx(address);
                4
            }
            0x8F => {
                let address = self.ea_abs();
                self.op_sax(address);
                4
            }
            0x90 => {
                self.op_bcc();
                2 + self.take_extra()
            }
            0x91 => {
                let address = self.ea_izy_w();
                self.op_sta(address);
                6
            }
            0x92 => {
                self.op_jam();
                11
            }
            0x93 => {
                let address = self.ea_izy_w();
                self.op_sha(address);
                6
            }
            0x94 => {
                let address = self.ea_zpx();
                self.op_sty(address);
                4
            }
            0x95 => {
                let address = self.ea_zpx();
                self.op_sta(address);
                4
            }
            0x96 => {
                let address = self.ea_zpy();
                self.op_stx(address);
                4
            }
            0x97 => {
                let address = self.ea_zpy();
                self.op_sax(address);
                4
            }
            0x98 => {
                self.op_tya();
                2
            }
            0x99 => {
                let address = self.ea_aby_w();
                self.op_sta(address);
                5
            }
            0x9A => {
                self.op_txs();
                2
            }
            0x9B => {
                let address = self.ea_aby_w();
                self.op_tas(address);
                5
            }
            0x9C => {
                let address = self.ea_abx_w();
                self.op_shy(address);
                5
            }
            0x9D => {
                let address = self.ea_abx_w();
                self.op_sta(address);
                5
            }
            0x9E => {
                let address = self.ea_aby_w();
                self.op_shx(address);
                5
            }
            0x9F => {
                let address = self.ea_aby_w();
                self.op_sha(address);
                5
            }
            0xA0 => {
                let address = self.ea_imm();
                self.op_ldy(address);
                2
            }
            0xA1 => {
                let address = self.ea_izx();
                self.op_lda(address);
                6
            }
            0xA2 => {
                let address = self.ea_imm();
                self.op_ldx(address);
                2
            }
            0xA3 => {
                let address = self.ea_izx();
                self.op_lax(address);
                6
            }
            0xA4 => {
                let address = self.ea_zp();
                self.op_ldy(address);
                3
            }
            0xA5 => {
                let address = self.ea_zp();
                self.op_lda(address);
                3
            }
            0xA6 => {
                let address = self.ea_zp();
                self.op_ldx(address);
                3
            }
            0xA7 => {
                let address = self.ea_zp();
                self.op_lax(address);
                3
            }
            0xA8 => {
                self.op_tay();
                2
            }
            0xA9 => {
                let address = self.ea_imm();
                self.op_lda(address);
                2
            }
            0xAA => {
                self.op_tax();
                2
            }
            0xAB => {
                let address = self.ea_imm();
                self.op_lxa(address);
                2
            }
            0xAC => {
                let address = self.ea_abs();
                self.op_ldy(address);
                4
            }
            0xAD => {
                let address = self.ea_abs();
                self.op_lda(address);
                4
            }
            0xAE => {
                let address = self.ea_abs();
                self.op_ldx(address);
                4
            }
            0xAF => {
                let address = self.ea_abs();
                self.op_lax(address);
                4
            }
            0xB0 => {
                self.op_bcs();
                2 + self.take_extra()
            }
            0xB1 => {
                let address = self.ea_izy();
                self.op_lda(address);
                5 + self.take_extra()
            }
            0xB2 => {
                self.op_jam();
                11
            }
            0xB3 => {
                let address = self.ea_izy();
                self.op_lax(address);
                5 + self.take_extra()
            }
            0xB4 => {
                let address = self.ea_zpx();
                self.op_ldy(address);
                4
            }
            0xB5 => {
                let address = self.ea_zpx();
                self.op_lda(address);
                4
            }
            0xB6 => {
                let address = self.ea_zpy();
                self.op_ldx(address);
                4
            }
            0xB7 => {
                let address = self.ea_zpy();
                self.op_lax(address);
                4
            }
            0xB8 => {
                self.op_clv();
                2
            }
            0xB9 => {
                let address = self.ea_aby();
                self.op_lda(address);
                4 + self.take_extra()
            }
            0xBA => {
                self.op_tsx();
                2
            }
            0xBB => {
                let address = self.ea_aby();
                self.op_las(address);
                4 + self.take_extra()
            }
            0xBC => {
                let address = self.ea_abx();
                self.op_ldy(address);
                4 + self.take_extra()
            }
            0xBD => {
                let address = self.ea_abx();
                self.op_lda(address);
                4 + self.take_extra()
            }
            0xBE => {
                let address = self.ea_aby();
                self.op_ldx(address);
                4 + self.take_extra()
            }
            0xBF => {
                let address = self.ea_aby();
                self.op_lax(address);
                4 + self.take_extra()
            }
            0xC0 => {
                let address = self.ea_imm();
                self.op_cpy(address);
                2
            }
            0xC1 => {
                let address = self.ea_izx();
                self.op_cmp(address);
                6
            }
            0xC2 => {
                let address = self.ea_imm();
                self.op_nop_read(address);
                2
            }
            0xC3 => {
                let address = self.ea_izx();
                self.op_dcp(address);
                8
            }
            0xC4 => {
                let address = self.ea_zp();
                self.op_cpy(address);
                3
            }
            0xC5 => {
                let address = self.ea_zp();
                self.op_cmp(address);
                3
            }
            0xC6 => {
                let address = self.ea_zp();
                self.op_dec(address);
                5
            }
            0xC7 => {
                let address = self.ea_zp();
                self.op_dcp(address);
                5
            }
            0xC8 => {
                self.op_iny();
                2
            }
            0xC9 => {
                let address = self.ea_imm();
                self.op_cmp(address);
                2
            }
            0xCA => {
                self.op_dex();
                2
            }
            0xCB => {
                let address = self.ea_imm();
                self.op_sbx(address);
                2
            }
            0xCC => {
                let address = self.ea_abs();
                self.op_cpy(address);
                4
            }
            0xCD => {
                let address = self.ea_abs();
                self.op_cmp(address);
                4
            }
            0xCE => {
                let address = self.ea_abs();
                self.op_dec(address);
                6
            }
            0xCF => {
                let address = self.ea_abs();
                self.op_dcp(address);
                6
            }
            0xD0 => {
                self.op_bne();
                2 + self.take_extra()
            }
            0xD1 => {
                let address = self.ea_izy();
                self.op_cmp(address);
                5 + self.take_extra()
            }
            0xD2 => {
                self.op_jam();
                11
            }
            0xD3 => {
                let address = self.ea_izy_w();
                self.op_dcp(address);
                8
            }
            0xD4 => {
                let address = self.ea_zpx();
                self.op_nop_read(address);
                4
            }
            0xD5 => {
                let address = self.ea_zpx();
                self.op_cmp(address);
                4
            }
            0xD6 => {
                let address = self.ea_zpx();
                self.op_dec(address);
                6
            }
            0xD7 => {
                let address = self.ea_zpx();
                self.op_dcp(address);
                6
            }
            0xD8 => {
                self.op_cld();
                2
            }
            0xD9 => {
                let address = self.ea_aby();
                self.op_cmp(address);
                4 + self.take_extra()
            }
            0xDA => {
                self.op_nop();
                2
            }
            0xDB => {
                let address = self.ea_aby_w();
                self.op_dcp(address);
                7
            }
            0xDC => {
                let address = self.ea_abx();
                self.op_nop_read(address);
                4 + self.take_extra()
            }
            0xDD => {
                let address = self.ea_abx();
                self.op_cmp(address);
                4 + self.take_extra()
            }
            0xDE => {
                let address = self.ea_abx_w();
                self.op_dec(address);
                7
            }
            0xDF => {
                let address = self.ea_abx_w();
                self.op_dcp(address);
                7
            }
            0xE0 => {
                let address = self.ea_imm();
                self.op_cpx(address);
                2
            }
            0xE1 => {
                let address = self.ea_izx();
                self.op_sbc(address);
                6
            }
            0xE2 => {
                let address = self.ea_imm();
                self.op_nop_read(address);
                2
            }
            0xE3 => {
                let address = self.ea_izx();
                self.op_isc(address);
                8
            }
            0xE4 => {
                let address = self.ea_zp();
                self.op_cpx(address);
                3
            }
            0xE5 => {
                let address = self.ea_zp();
                self.op_sbc(address);
                3
            }
            0xE6 => {
                let address = self.ea_zp();
                self.op_inc(address);
                5
            }
            0xE7 => {
                let address = self.ea_zp();
                self.op_isc(address);
                5
            }
            0xE8 => {
                self.op_inx();
                2
            }
            0xE9 => {
                let address = self.ea_imm();
                self.op_sbc(address);
                2
            }
            0xEA => {
                self.op_nop();
                2
            }
            0xEB => {
                let address = self.ea_imm();
                self.op_usbc(address);
                2
            }
            0xEC => {
                let address = self.ea_abs();
                self.op_cpx(address);
                4
            }
            0xED => {
                let address = self.ea_abs();
                self.op_sbc(address);
                4
            }
            0xEE => {
                let address = self.ea_abs();
                self.op_inc(address);
                6
            }
            0xEF => {
                let address = self.ea_abs();
                self.op_isc(address);
                6
            }
            0xF0 => {
                self.op_beq();
                2 + self.take_extra()
            }
            0xF1 => {
                let address = self.ea_izy();
                self.op_sbc(address);
                5 + self.take_extra()
            }
            0xF2 => {
                self.op_jam();
                11
            }
            0xF3 => {
                let address = self.ea_izy_w();
                self.op_isc(address);
                8
            }
            0xF4 => {
                let address = self.ea_zpx();
                self.op_nop_read(address);
                4
            }
            0xF5 => {
                let address = self.ea_zpx();
                self.op_sbc(address);
                4
            }
            0xF6 => {
                let address = self.ea_zpx();
                self.op_inc(address);
                6
            }
            0xF7 => {
                let address = self.ea_zpx();
                self.op_isc(address);
                6
            }
            0xF8 => {
                self.op_sed();
                2
            }
            0xF9 => {
                let address = self.ea_aby();
                self.op_sbc(address);
                4 + self.take_extra()
            }
            0xFA => {
                self.op_nop();
                2
            }
            0xFB => {
                let address = self.ea_aby_w();
                self.op_isc(address);
                7
            }
            0xFC => {
                let address = self.ea_abx();
                self.op_nop_read(address);
                4 + self.take_extra()
            }
            0xFD => {
                let address = self.ea_abx();
                self.op_sbc(address);
                4 + self.take_extra()
            }
            0xFE => {
                let address = self.ea_abx_w();
                self.op_inc(address);
                7
            }
            0xFF => {
                let address = self.ea_abx_w();
                self.op_isc(address);
                7
            }
        }
    }
}
