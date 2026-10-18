//! Reader for the GFx v8 movie containers (`.gfx`, Scaleform GFx 2.x exporter 0x0214): SWF-8 style tags,
//! ActionScript 1/2 bytecode and the GFx extension tags. No rendering and no ActionScript VM.
#![forbid(unsafe_code)]

pub mod action;
pub mod bink;
mod bink_tables;
pub mod bink_video;
mod coverage;
mod file;
mod reader;
pub mod shape;
mod tags;
mod types;

pub use action::{Action, ActionData, PushValue, disassemble, mnemonic};
pub use coverage::Coverage;
pub use file::GfxFile;
pub use reader::FormatError;
pub use tags::*;
pub use types::{ColorTransform, Matrix, Rect, Rgba};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_double_has_swapped_halves() {
        // 1.5 = 0x3FF8_0000_0000_0000 -> stored as low word then high word
        let mut b = vec![0x96, 9, 0, 6];
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0x3FF8_0000u32.to_le_bytes());
        b.push(0);
        let a = disassemble(&b).unwrap();
        assert_eq!(a[0].data, ActionData::Push(vec![PushValue::Double(1.5)]));
        assert_eq!(a[0].mnemonic(), "Push");
    }

    #[test]
    fn block_must_end_on_end() {
        assert!(disassemble(&[0x07, 0x00]).is_ok());
        assert!(disassemble(&[0x07]).is_err());
        assert!(disassemble(&[0x07, 0x00, 0x00]).is_err());
        assert!(disassemble(&[0x02, 0x00]).is_err(), "0x02 is not an AS1/2 opcode");
    }

    #[test]
    fn define_function_body_is_inline() {
        let mut b = vec![0x9B, 6, 0];
        b.extend_from_slice(b"f\0");
        b.extend_from_slice(&[0, 0, 1, 0]);
        b.extend_from_slice(&[0x07, 0x00]);
        let a = disassemble(&b).unwrap();
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].data, ActionData::DefineFunction { name: "f".into(), params: vec![], code_size: 1 });
    }

    #[test]
    fn rejects_foreign_files() {
        assert!(GfxFile::parse(b"CWS\x08\x08\0\0\0").is_err());
        assert!(GfxFile::parse(b"GFX\x08\x09\0\0\0").is_err());
    }
}
