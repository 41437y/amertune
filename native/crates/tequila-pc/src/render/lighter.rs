//! Lighter programs in the place of the pack's: 68 of the title's (96 with their stages) that Tequila 0.8.1 wrote anew to do the same with less work
//! (`render/pack.rs` and `shaders/native_overrides`, GPL-3.0-or-later). They bind, take and hand on what those of the pack do; one whose bindings are
//! others in the player's pack is left out. Of the 22 more it has, amertune's own programs are in the pack and stay.
//!
//! `LARP_PC_NATIVE_SHADERS=0` leaves the pack's.
use super::compiled::{NAMELESS, Name, name};
use super::desc::Stage;
use super::theirs;

struct Lighter {
    hash: u64,
    stage: Stage,
    /// The first half of the BLAKE3 digest of the binding data it was written for, in hex.
    binds: &'static str,
    nvidia: bool,
    code: &'static [u8],
}

const fn of(hash: u64, stage: Stage, binds: &'static str, nvidia: bool, code: &'static [u8]) -> Lighter {
    Lighter { hash, stage, binds, nvidia, code }
}

const ALL: &[Lighter] = &[
    of(0x0a5e_cfee_6b79_e13b, Stage::Compute, "c75631e35cc7a611", true, include_bytes!("../../shaders/native_overrides/0a5ecfee6b79e13b.compute.dxil")),
    of(0x0c02_8454_b585_43f0, Stage::Compute, "92a48d1eeb3d5a39", true, include_bytes!("../../shaders/native_overrides/0c028454b58543f0.compute.dxil")),
    of(0x0d9d_1c59_733d_6340, Stage::Mesh, "70d04ed6ba0cf474", false, include_bytes!("../../shaders/native_overrides/0d9d1c59733d6340.mesh.dxil")),
    of(0x0e67_2d60_a143_115e, Stage::Pixel, "73bba4ee9baf1eb2", false, include_bytes!("../../shaders/native_overrides/0e672d60a143115e.pixel.dxil")),
    of(0x0e67_2d60_a143_115e, Stage::Quad, "68f77d3562399819", false, include_bytes!("../../shaders/native_overrides/0e672d60a143115e.quad-mask-pixel.dxil")),
    of(0x15c3_4c90_6ac8_b908, Stage::Pixel, "2d59a54e2c6fd7f7", false, include_bytes!("../../shaders/native_overrides/15c34c906ac8b908.pixel.dxil")),
    of(0x15c3_4c90_6ac8_b908, Stage::Quad, "c4a714c739ed6113", false, include_bytes!("../../shaders/native_overrides/15c34c906ac8b908.quad-mask-pixel.dxil")),
    of(0x1702_071f_810b_ed34, Stage::Pixel, "8ae1c9f9b46b7775", false, include_bytes!("../../shaders/native_overrides/1702071f810bed34.pixel.dxil")),
    of(0x1702_071f_810b_ed34, Stage::Quad, "b042e4a383356aa8", false, include_bytes!("../../shaders/native_overrides/1702071f810bed34.quad-mask-pixel.dxil")),
    of(0x18bb_b989_c875_c8fb, Stage::Mesh, "1ba8627acbc9b0ea", false, include_bytes!("../../shaders/native_overrides/18bbb989c875c8fb.mesh.dxil")),
    of(0x2ee0_26ab_4e20_bbd5, Stage::Mesh, "8e7ba5cea4cf663d", false, include_bytes!("../../shaders/native_overrides/2ee026ab4e20bbd5.mesh.dxil")),
    of(0x321d_411b_20a3_5ef9, Stage::Mesh, "6243898db34608ec", false, include_bytes!("../../shaders/native_overrides/321d411b20a35ef9.mesh.dxil")),
    of(0x3711_fdad_4565_38a1, Stage::Pixel, "29de5d2dc6a5a9cc", true, include_bytes!("../../shaders/native_overrides/3711fdad456538a1.pixel.dxil")),
    of(0x3711_fdad_4565_38a1, Stage::Quad, "2b5a498b7e774c44", true, include_bytes!("../../shaders/native_overrides/3711fdad456538a1.quad-mask-pixel.dxil")),
    of(0x39f0_e9ae_b156_a61c, Stage::Compute, "358419ff40c52b2e", true, include_bytes!("../../shaders/native_overrides/39f0e9aeb156a61c.compute.dxil")),
    of(0x3b47_1c12_2be7_9b3e, Stage::Compute, "2b5799969c905409", false, include_bytes!("../../shaders/native_overrides/3b471c122be79b3e.compute.dxil")),
    of(0x3e28_ebd6_128b_d351, Stage::Compute, "d4d08c5482fc8bc2", false, include_bytes!("../../shaders/native_overrides/3e28ebd6128bd351.compute.dxil")),
    of(0x3e69_92c0_64c7_2c10, Stage::Mesh, "57c21e5923ad785c", false, include_bytes!("../../shaders/native_overrides/3e6992c064c72c10.mesh.dxil")),
    of(0x41b1_fbed_3ee9_b8ff, Stage::Mesh, "6ff622d7dfe76b91", false, include_bytes!("../../shaders/native_overrides/41b1fbed3ee9b8ff.mesh.dxil")),
    of(0x422b_8982_321f_5205, Stage::Compute, "1de968086fdc61b2", true, include_bytes!("../../shaders/native_overrides/422b8982321f5205.compute.dxil")),
    of(0x488b_335d_556e_f168, Stage::Pixel, "da0336e6bc753d99", false, include_bytes!("../../shaders/native_overrides/488b335d556ef168.pixel.dxil")),
    of(0x488b_335d_556e_f168, Stage::Quad, "8b0a24977a5f5db1", false, include_bytes!("../../shaders/native_overrides/488b335d556ef168.quad-mask-pixel.dxil")),
    of(0x4e65_e428_0be4_7b4b, Stage::Compute, "20c79870cda5e15e", false, include_bytes!("../../shaders/native_overrides/4e65e4280be47b4b.compute.dxil")),
    of(0x4ee6_e34d_8e00_8c63, Stage::Mesh, "6ff622d7dfe76b91", false, include_bytes!("../../shaders/native_overrides/4ee6e34d8e008c63.mesh.dxil")),
    of(0x565c_c0b3_8920_b229, Stage::Compute, "f32b219eb8071872", false, include_bytes!("../../shaders/native_overrides/565cc0b38920b229.compute.dxil")),
    of(0x573d_1857_e903_fab5, Stage::Pixel, "bc2092d74ff1fcac", false, include_bytes!("../../shaders/native_overrides/573d1857e903fab5.pixel.dxil")),
    of(0x573d_1857_e903_fab5, Stage::Quad, "f42cabc3002da2bd", false, include_bytes!("../../shaders/native_overrides/573d1857e903fab5.quad-mask-pixel.dxil")),
    of(0x59b1_ba49_4f18_c894, Stage::Pixel, "48147ecfac45a228", false, include_bytes!("../../shaders/native_overrides/59b1ba494f18c894.pixel.dxil")),
    of(0x59b1_ba49_4f18_c894, Stage::Quad, "7e6f96ca65c68795", false, include_bytes!("../../shaders/native_overrides/59b1ba494f18c894.quad-mask-pixel.dxil")),
    of(0x5a51_983c_7d66_607b, Stage::Compute, "6b90a23f876ee2f5", true, include_bytes!("../../shaders/native_overrides/5a51983c7d66607b.compute.dxil")),
    of(0x5b6e_ed17_c131_f881, Stage::Compute, "99f67003c4a64cfc", true, include_bytes!("../../shaders/native_overrides/5b6eed17c131f881.compute.dxil")),
    of(0x5c62_24a6_bc3a_4066, Stage::Compute, "26d9d6d93414a1d9", false, include_bytes!("../../shaders/native_overrides/5c6224a6bc3a4066.compute.dxil")),
    of(0x5cde_73a5_84c9_955a, Stage::Mesh, "796bde05973fe1f7", false, include_bytes!("../../shaders/native_overrides/5cde73a584c9955a.mesh.dxil")),
    of(0x5cf0_0dc3_9042_edaf, Stage::Compute, "f30d50412d8d8f93", true, include_bytes!("../../shaders/native_overrides/5cf00dc39042edaf.compute.dxil")),
    of(0x60aa_3af5_24b8_e3d4, Stage::Pixel, "8ae30cb0c62db5f3", true, include_bytes!("../../shaders/native_overrides/60aa3af524b8e3d4.pixel.dxil")),
    of(0x60aa_3af5_24b8_e3d4, Stage::Quad, "410568fb87aa797b", true, include_bytes!("../../shaders/native_overrides/60aa3af524b8e3d4.quad-mask-pixel.dxil")),
    of(0x612d_f297_5f09_11b8, Stage::Pixel, "163559cc203d0dea", false, include_bytes!("../../shaders/native_overrides/612df2975f0911b8.pixel.dxil")),
    of(0x612d_f297_5f09_11b8, Stage::Quad, "a1ab0962dc21d6de", false, include_bytes!("../../shaders/native_overrides/612df2975f0911b8.quad-mask-pixel.dxil")),
    of(0x6495_2657_564a_c80b, Stage::Pixel, "54cdbeb7fb4d735a", false, include_bytes!("../../shaders/native_overrides/64952657564ac80b.pixel.dxil")),
    of(0x6495_2657_564a_c80b, Stage::Quad, "ef9a96d2905aed7a", false, include_bytes!("../../shaders/native_overrides/64952657564ac80b.quad-mask-pixel.dxil")),
    of(0x6578_e645_5aa7_bedc, Stage::Pixel, "a8809bcb3b243728", false, include_bytes!("../../shaders/native_overrides/6578e6455aa7bedc.pixel.dxil")),
    of(0x6578_e645_5aa7_bedc, Stage::Quad, "0f6ebaef4838ba9c", false, include_bytes!("../../shaders/native_overrides/6578e6455aa7bedc.quad-mask-pixel.dxil")),
    of(0x6800_ca45_31a4_15e8, Stage::Pixel, "802c373505807087", false, include_bytes!("../../shaders/native_overrides/6800ca4531a415e8.pixel.dxil")),
    of(0x6800_ca45_31a4_15e8, Stage::Quad, "a00ff4bc84da1c5b", false, include_bytes!("../../shaders/native_overrides/6800ca4531a415e8.quad-mask-pixel.dxil")),
    of(0x6802_9c67_dca0_1425, Stage::Compute, "b5db60922ed8f5ae", false, include_bytes!("../../shaders/native_overrides/68029c67dca01425.compute.dxil")),
    of(0x6bb4_93a3_9685_ddcc, Stage::Compute, "f531441bff707250", false, include_bytes!("../../shaders/native_overrides/6bb493a39685ddcc.compute.dxil")),
    of(0x6e3d_d0a7_22db_7fbd, Stage::Pixel, "c46ed00c8333c195", false, include_bytes!("../../shaders/native_overrides/6e3dd0a722db7fbd.pixel.dxil")),
    of(0x6e3d_d0a7_22db_7fbd, Stage::Quad, "b5b74876f8672744", false, include_bytes!("../../shaders/native_overrides/6e3dd0a722db7fbd.quad-mask-pixel.dxil")),
    of(0x7923_14ea_e4f7_da77, Stage::Mesh, "57c21e5923ad785c", false, include_bytes!("../../shaders/native_overrides/792314eae4f7da77.mesh.dxil")),
    of(0x7bde_fdfd_e461_f6e3, Stage::Pixel, "424d2e3960730684", true, include_bytes!("../../shaders/native_overrides/7bdefdfde461f6e3.pixel.dxil")),
    of(0x7bde_fdfd_e461_f6e3, Stage::Quad, "06273df02bf5ba90", true, include_bytes!("../../shaders/native_overrides/7bdefdfde461f6e3.quad-mask-pixel.dxil")),
    of(0x84ca_b312_955c_0693, Stage::Compute, "abc0ab29a968e087", false, include_bytes!("../../shaders/native_overrides/84cab312955c0693.compute.dxil")),
    of(0x84fa_3f0e_36ec_63f4, Stage::Pixel, "452d6c98eec1dfd0", true, include_bytes!("../../shaders/native_overrides/84fa3f0e36ec63f4.pixel.dxil")),
    of(0x84fa_3f0e_36ec_63f4, Stage::Quad, "0a57d7f7de663c1c", true, include_bytes!("../../shaders/native_overrides/84fa3f0e36ec63f4.quad-mask-pixel.dxil")),
    of(0x8f9e_b68d_0c6d_d5cf, Stage::Compute, "777c2c08cbe46f6c", false, include_bytes!("../../shaders/native_overrides/8f9eb68d0c6dd5cf.compute.dxil")),
    of(0x9037_76ba_469c_8bac, Stage::Mesh, "6dcbfb955968451d", false, include_bytes!("../../shaders/native_overrides/903776ba469c8bac.mesh.dxil")),
    of(0x9146_291b_38ea_9ce1, Stage::Compute, "0e5f8ae5df1a1bca", false, include_bytes!("../../shaders/native_overrides/9146291b38ea9ce1.compute.dxil")),
    of(0x93cb_d0fb_e56c_13e3, Stage::Compute, "9abbfed6490d9af0", false, include_bytes!("../../shaders/native_overrides/93cbd0fbe56c13e3.compute.dxil")),
    of(0x983a_4ff5_b7f5_e8b6, Stage::Pixel, "901e7579600f1d27", false, include_bytes!("../../shaders/native_overrides/983a4ff5b7f5e8b6.pixel.dxil")),
    of(0x983a_4ff5_b7f5_e8b6, Stage::Quad, "f194a2880e21e106", false, include_bytes!("../../shaders/native_overrides/983a4ff5b7f5e8b6.quad-mask-pixel.dxil")),
    of(0x9b75_e0fb_dd13_c3aa, Stage::Pixel, "c156ded8e9844d5e", false, include_bytes!("../../shaders/native_overrides/9b75e0fbdd13c3aa.pixel.dxil")),
    of(0x9b75_e0fb_dd13_c3aa, Stage::Quad, "53c680083aabbd19", false, include_bytes!("../../shaders/native_overrides/9b75e0fbdd13c3aa.quad-mask-pixel.dxil")),
    of(0x9c4c_292a_e0e2_57c9, Stage::Pixel, "5d0047155bd35ac8", false, include_bytes!("../../shaders/native_overrides/9c4c292ae0e257c9.pixel.dxil")),
    of(0x9c4c_292a_e0e2_57c9, Stage::Quad, "06a36192e6f188fe", false, include_bytes!("../../shaders/native_overrides/9c4c292ae0e257c9.quad-mask-pixel.dxil")),
    of(0x9e67_b86c_ed35_7358, Stage::Pixel, "c7de3aec975cb4c8", false, include_bytes!("../../shaders/native_overrides/9e67b86ced357358.pixel.dxil")),
    of(0x9e67_b86c_ed35_7358, Stage::Quad, "341fdd456031a0d9", false, include_bytes!("../../shaders/native_overrides/9e67b86ced357358.quad-mask-pixel.dxil")),
    of(0xa53a_7977_fe76_2268, Stage::Compute, "450b4f6d387f2093", true, include_bytes!("../../shaders/native_overrides/a53a7977fe762268.compute.dxil")),
    of(0xadb3_ace5_98f9_5ee2, Stage::Mesh, "f70a7a1b8bf530f5", false, include_bytes!("../../shaders/native_overrides/adb3ace598f95ee2.mesh.dxil")),
    of(0xb0e2_93b1_b8fa_5a77, Stage::Pixel, "a937d07d0dd4171d", false, include_bytes!("../../shaders/native_overrides/b0e293b1b8fa5a77.pixel.dxil")),
    of(0xb0e2_93b1_b8fa_5a77, Stage::Quad, "690d85ca459f05a4", false, include_bytes!("../../shaders/native_overrides/b0e293b1b8fa5a77.quad-mask-pixel.dxil")),
    of(0xb36c_288f_ccc7_67b0, Stage::Pixel, "e8a59a624a5e5615", false, include_bytes!("../../shaders/native_overrides/b36c288fccc767b0.pixel.dxil")),
    of(0xb36c_288f_ccc7_67b0, Stage::Quad, "d689bb90d49978ec", false, include_bytes!("../../shaders/native_overrides/b36c288fccc767b0.quad-mask-pixel.dxil")),
    of(0xb7a8_1f5b_96f4_ca93, Stage::Mesh, "efd5dfb6620129fb", false, include_bytes!("../../shaders/native_overrides/b7a81f5b96f4ca93.mesh.dxil")),
    of(0xb8ca_32a6_899b_87fb, Stage::Pixel, "1dfd52153e507035", false, include_bytes!("../../shaders/native_overrides/b8ca32a6899b87fb.pixel.dxil")),
    of(0xb8ca_32a6_899b_87fb, Stage::Quad, "529db6e87b8570ad", false, include_bytes!("../../shaders/native_overrides/b8ca32a6899b87fb.quad-mask-pixel.dxil")),
    of(0xbad0_1f53_f532_48e5, Stage::Compute, "90df2d24e640da1e", true, include_bytes!("../../shaders/native_overrides/bad01f53f53248e5.compute.dxil")),
    of(0xbfad_8c67_43ac_5977, Stage::Compute, "3847137fa5548efd", false, include_bytes!("../../shaders/native_overrides/bfad8c6743ac5977.compute.dxil")),
    of(0xc944_3dc5_23f5_1e29, Stage::Pixel, "0dab370b0cb23469", false, include_bytes!("../../shaders/native_overrides/c9443dc523f51e29.pixel.dxil")),
    of(0xc944_3dc5_23f5_1e29, Stage::Quad, "308f379835fde5ee", false, include_bytes!("../../shaders/native_overrides/c9443dc523f51e29.quad-mask-pixel.dxil")),
    of(0xc94c_4c7b_5775_cc2b, Stage::Pixel, "cef1ee4c8b4bb564", false, include_bytes!("../../shaders/native_overrides/c94c4c7b5775cc2b.pixel.dxil")),
    of(0xc94c_4c7b_5775_cc2b, Stage::Quad, "cf9fd3ef6ca52bf6", false, include_bytes!("../../shaders/native_overrides/c94c4c7b5775cc2b.quad-mask-pixel.dxil")),
    of(0xc962_201c_ddbd_d7dd, Stage::Mesh, "04bbb28c82742bd2", false, include_bytes!("../../shaders/native_overrides/c962201cddbdd7dd.mesh.dxil")),
    of(0xca2e_b17e_bc82_d5bf, Stage::Mesh, "1f074af35dc199ca", false, include_bytes!("../../shaders/native_overrides/ca2eb17ebc82d5bf.mesh.dxil")),
    of(0xcb6a_dcc6_da26_13ff, Stage::Compute, "d566036a86e08a74", false, include_bytes!("../../shaders/native_overrides/cb6adcc6da2613ff.compute.dxil")),
    of(0xd4f7_cbbb_f181_e452, Stage::Pixel, "f2ed702b30a30473", false, include_bytes!("../../shaders/native_overrides/d4f7cbbbf181e452.pixel.dxil")),
    of(0xd4f7_cbbb_f181_e452, Stage::Quad, "f8e43aa648f034b1", false, include_bytes!("../../shaders/native_overrides/d4f7cbbbf181e452.quad-mask-pixel.dxil")),
    of(0xda22_b2ad_fd4f_76d3, Stage::Mesh, "61c30b48f019d267", false, include_bytes!("../../shaders/native_overrides/da22b2adfd4f76d3.mesh.dxil")),
    of(0xe535_cfd7_baac_93b8, Stage::Compute, "fb593a8f3ae485e7", true, include_bytes!("../../shaders/native_overrides/e535cfd7baac93b8.compute.dxil")),
    of(0xe5a6_ec76_5799_0b89, Stage::Pixel, "a5d7b90b4626ae78", false, include_bytes!("../../shaders/native_overrides/e5a6ec7657990b89.pixel.dxil")),
    of(0xe5a6_ec76_5799_0b89, Stage::Quad, "7e298cd268871ac2", false, include_bytes!("../../shaders/native_overrides/e5a6ec7657990b89.quad-mask-pixel.dxil")),
    of(0xe5e9_af2b_bd2c_006a, Stage::Pixel, "98e705dc77e77434", true, include_bytes!("../../shaders/native_overrides/e5e9af2bbd2c006a.pixel.dxil")),
    of(0xe5e9_af2b_bd2c_006a, Stage::Quad, "9b1b8957a1868ca4", true, include_bytes!("../../shaders/native_overrides/e5e9af2bbd2c006a.quad-mask-pixel.dxil")),
    of(0xe6d8_226a_6870_f577, Stage::Compute, "7a24bd7ee69b7b4a", false, include_bytes!("../../shaders/native_overrides/e6d8226a6870f577.compute.dxil")),
    of(0xe819_d0b3_1c21_3166, Stage::Pixel, "5ffd2b5aba98ac49", false, include_bytes!("../../shaders/native_overrides/e819d0b31c213166.pixel.dxil")),
    of(0xe819_d0b3_1c21_3166, Stage::Quad, "c5e2251f43c92423", false, include_bytes!("../../shaders/native_overrides/e819d0b31c213166.quad-mask-pixel.dxil")),
    of(0xea2e_adde_5509_0b27, Stage::Mesh, "57c21e5923ad785c", false, include_bytes!("../../shaders/native_overrides/ea2eadde55090b27.mesh.dxil")),
];

fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Those that run on this card, if any are to.
pub(super) struct Lighters {
    on: bool,
    nvidia: bool,
}

impl Lighters {
    pub(super) fn asked() -> Self {
        Self { on: wanted(std::env::var("LARP_PC_NATIVE_SHADERS").ok().as_deref()), nvidia: super::is_nvidia() }
    }

    fn there(&self) -> impl Iterator<Item = &'static Lighter> + '_ {
        ALL.iter().filter(|l| self.on && (self.nvidia || !l.nvidia))
    }

    /// The one for program `hash` of `stage`, which binds `bindings` in the pack.
    pub(super) fn find(&self, hash: u64, stage: Stage, bindings: &[u8]) -> Option<&'static [u8]> {
        let lighter = self.there().find(|l| l.hash == hash && l.stage == stage)?;
        // (Whoever asks for the title's own program, or its mesh programs, gets it.)
        if theirs::wanted(hash) || (stage == Stage::Mesh && !theirs::instead(hash)) {
            return None;
        }
        (blake3::hash(bindings).to_hex()[..16] == *lighter.binds).then_some(lighter.code)
    }

    /// Another name for other programs: what was found to be all there with some says nothing about others ([`super::prepare`]).
    pub(super) fn named(&self) -> Name {
        self.there().fold(NAMELESS, |all, l| name(name(all, &l.hash.to_le_bytes()), blake3::hash(l.code).as_bytes()))
    }

    /// For the log, once.
    pub(super) fn says(&self) {
        match self.there().count() {
            0 => tracing::info!("PC renderer: no lighter programs (LARP_PC_NATIVE_SHADERS)"),
            n => tracing::info!("PC renderer: {n} lighter programs are there for the pack's (LARP_PC_NATIVE_SHADERS=0 leaves those)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NVIDIA: Lighters = Lighters { on: true, nvidia: true };
    const OTHER: Lighters = Lighters { on: true, nvidia: false };
    const OFF: Lighters = Lighters { on: false, nvidia: true };

    #[test]
    fn each_is_a_whole_signed_program_and_there_once() {
        for (i, l) in ALL.iter().enumerate() {
            assert!(l.code.starts_with(b"DXBC") && l.code[4..20].iter().any(|b| *b != 0), "{:016x}", l.hash);
            assert_eq!(u32::from_le_bytes(l.code[24..28].try_into().unwrap()) as usize, l.code.len(), "{:016x}", l.hash);
            assert!(ALL[..i].iter().all(|o| (o.hash, o.stage) != (l.hash, l.stage)), "{:016x}", l.hash);
        }
        assert_eq!((NVIDIA.there().count(), OFF.there().count()), (96, 0));
        assert!(OTHER.there().count() < 96 && OTHER.there().all(|l| !l.nvidia));
    }

    #[test]
    fn other_programs_have_another_name() {
        assert!(NVIDIA.named() != OTHER.named() && NVIDIA.named() != OFF.named() && NVIDIA.named() == NVIDIA.named());
        assert!(wanted(None) && wanted(Some("1")) && !wanted(Some(" Off ")));
    }

    #[test]
    fn one_for_other_bindings_is_left_out() {
        assert!(NVIDIA.find(ALL[0].hash, ALL[0].stage, b"others").is_none());
    }

    /// With the pack of this PC, as the others that need it.
    #[test]
    #[ignore = "needs a real pack"]
    fn all_fit_the_pack() {
        let pack = crate::render::pack::Pack::open(&crate::render::pack::tests::real()).unwrap();
        for l in ALL {
            assert!(pack.lighter(l.hash, l.stage, &NVIDIA).is_some(), "{:016x} {:?}", l.hash, l.stage);
        }
    }
}
