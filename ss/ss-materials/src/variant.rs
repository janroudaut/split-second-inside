//! The device variant digit of the shader names (docs/33 section 4.2): the byte `0x50d340` stores at `+0xb50` of the
//! device object `[0xd64708]` and `0x5105f0` turns into the first character of a block name.

/// Results of the `CheckDeviceFormat` tests of `0x50d340`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DepthSupport {
    /// `D3DFMT_INTZ` as a depth-stencil texture.
    pub intz: bool,
    pub rawz: bool,
    pub df24: bool,
    pub df16: bool,
    /// `D3DFMT_A16B16G16R16F` as a vertex texture (usage `0x100000`).
    pub vertex_texture_rgba16f: bool,
}

/// `INTZ` 1, `RAWZ` 2, `DF24` and `DF16` 3, none 0; 3 and 4 become 5 without the vertex-texture format.
pub fn depth_variant(c: &DepthSupport) -> u8 {
    let mode = match (c.intz, c.rawz, c.df24 || c.df16) {
        (true, ..) => 1,
        (_, true, _) => 2,
        (_, _, true) => 3,
        _ => 0,
    };
    if matches!(mode, 3 | 4) && !c.vertex_texture_rgba16f { 5 } else { mode }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_in_the_order_of_the_exe() {
        let all = DepthSupport { intz: true, rawz: true, df24: true, df16: true, vertex_texture_rgba16f: true };
        assert_eq!(depth_variant(&all), 1);
        assert_eq!(depth_variant(&DepthSupport { intz: false, ..all }), 2);
        assert_eq!(depth_variant(&DepthSupport { intz: false, rawz: false, df16: false, ..all }), 3);
        assert_eq!(depth_variant(&DepthSupport { intz: false, rawz: false, vertex_texture_rgba16f: false, ..all }), 5);
        assert_eq!(depth_variant(&DepthSupport::default()), 0);
        assert_eq!(depth_variant(&DepthSupport { intz: true, ..Default::default() }), 1);
    }
}
