use ss_display::*;

const INTEL: u32 = 0x8086;
const NVIDIA: u32 = 0x10de;
const AMD: u32 = 0x1002;

fn d(name: &str, vendor: u32, kind: Kind, api: Api, ok: bool) -> AdapterDesc {
    AdapterDesc { name: name.into(), vendor, kind, api, driver: "drv".into(), surface_ok: ok }
}
fn pick(a: &[AdapterDesc]) -> usize {
    select(a, &Pref::Auto).unwrap().index
}

fn intel_nvidia_windows(nv_ok: bool) -> Vec<AdapterDesc> {
    vec![
        d("Intel(R) UHD Graphics", INTEL, Kind::Integrated, Api::Vulkan, true),
        d("NVIDIA GeForce RTX 3060 Laptop GPU", NVIDIA, Kind::Discrete, Api::Vulkan, nv_ok),
        d("Intel(R) UHD Graphics", INTEL, Kind::Integrated, Api::Dx12, true),
        d("NVIDIA GeForce RTX 3060 Laptop GPU", NVIDIA, Kind::Discrete, Api::Dx12, nv_ok),
        d("Microsoft Basic Render Driver", 0x1414, Kind::Cpu, Api::Dx12, true),
    ]
}

#[test]
fn hybrid_laptop_prefers_discrete_dx12() {
    let a = intel_nvidia_windows(true);
    let c = select(&a, &Pref::Auto).unwrap();
    assert_eq!(c.index, 3);
    assert!(c.log.contains("hybrid system") && c.log.contains("Intel(R) UHD"), "{}", c.log);
}

#[test]
fn hybrid_laptop_order_does_not_matter() {
    let mut a = intel_nvidia_windows(true);
    a.reverse();
    assert_eq!(a[pick(&a)].name, "NVIDIA GeForce RTX 3060 Laptop GPU");
    assert_eq!(a[pick(&a)].api, Api::Dx12);
}

#[test]
fn discrete_rejecting_surface_falls_back_with_reason() {
    let a = intel_nvidia_windows(false);
    let c = select(&a, &Pref::Auto).unwrap();
    assert_eq!(c.index, 2, "integrated DX12");
    assert!(c.log.contains("cannot present to the surface, falling back"), "{}", c.log);
}

#[test]
fn amd_apu_plus_dgpu() {
    let a = vec![
        d("AMD Radeon(TM) Graphics", AMD, Kind::Integrated, Api::Dx12, true),
        d("AMD Radeon RX 6700M", AMD, Kind::Discrete, Api::Dx12, true),
        d("AMD Radeon RX 6700M", AMD, Kind::Discrete, Api::Vulkan, true),
    ];
    assert_eq!(pick(&a), 1);
}

#[test]
fn single_igpu_desktop_nvidia_and_virtual() {
    assert_eq!(pick(&[d("Intel(R) Iris(R) Xe", INTEL, Kind::Integrated, Api::Vulkan, true)]), 0);
    let nv = [d("NVIDIA GeForce RTX 4070", NVIDIA, Kind::Discrete, Api::Vulkan, true)];
    let c = select(&nv, &Pref::Auto).unwrap();
    assert!(c.log.contains("discrete GPU preferred") && !c.log.contains("hybrid"));
    let v = [d("llvmpipe (LLVM 15)", 0x10005, Kind::Cpu, Api::Vulkan, true), d("Virtio GPU", 0x1af4, Kind::Virtual, Api::Vulkan, true)];
    assert_eq!(pick(&v), 1, "virtual before software");
}

#[test]
fn wsl_llvmpipe_only_and_misreported_software() {
    let a = [d("llvmpipe (LLVM 20.1.2, 256 bits)", 0x10005, Kind::Cpu, Api::Vulkan, true)];
    assert_eq!(pick(&a), 0);
    let a = [d("llvmpipe (LLVM 20)", 0x10005, Kind::Other, Api::Vulkan, true), d("Some GPU", 1, Kind::Other, Api::Vulkan, true)];
    assert_eq!(pick(&a), 1, "name marks llvmpipe as software");
}

#[test]
fn overrides() {
    let a = intel_nvidia_windows(true);
    assert_eq!(select(&a, &Pref::parse("intel")).unwrap().index, 2, "best backend among the matches");
    assert_eq!(select(&a, &Pref::parse("0")).unwrap().index, 0);
    assert_eq!(select(&a, &Pref::from_sources(Some("1"), Some("intel"))).unwrap().index, 1, "flag beats env");
    assert_eq!(select(&a, &Pref::from_sources(None, Some("intel"))).unwrap().index, 2);
    let c = select(&a, &Pref::parse("radeon")).unwrap();
    assert_eq!(c.index, 3);
    assert!(c.log.contains("matches no surface-compatible adapter"), "{}", c.log);
    let c = select(&a, &Pref::Index(99)).unwrap();
    assert_eq!(c.index, 3);
    assert!(c.log.contains("out of range"));
    assert_eq!(Pref::parse(" AUTO "), Pref::Auto);
    assert_eq!(Pref::from_sources(None, None), Pref::Auto);
}

#[test]
fn override_on_rejected_adapter_falls_back() {
    let a = intel_nvidia_windows(false);
    let c = select(&a, &Pref::Index(3)).unwrap();
    assert_eq!(c.index, 2);
    assert!(c.log.contains("cannot present to the surface"));
}

#[test]
fn errors_and_stable_ties() {
    assert_eq!(select(&[], &Pref::Auto).unwrap_err(), SelectError::Empty);
    let a = [d("X", 1, Kind::Discrete, Api::Vulkan, false)];
    assert_eq!(select(&a, &Pref::Auto).unwrap_err(), SelectError::NoneCompatible);
    let a = [d("A", 1, Kind::Discrete, Api::Vulkan, true), d("B", 1, Kind::Discrete, Api::Vulkan, true)];
    assert_eq!(pick(&a), 0, "equal rank keeps the lowest index");
    assert_eq!(listing(&a).len(), 2);
}
