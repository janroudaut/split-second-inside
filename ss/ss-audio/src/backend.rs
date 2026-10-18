//! Output device boundary. The core only renders blocks; a backend owns the device and calls `render`
//! from its audio callback (native: `cpal` in ss-native; web: an AudioWorklet or ScriptProcessor in ss-web).

pub type RenderFn = Box<dyn FnMut(&mut [f32]) + Send>;

pub trait AudioBackend {
    fn sample_rate(&self) -> u32;
    /// Starts pulling interleaved stereo f32 blocks from `render`.
    fn start(&mut self, render: RenderFn) -> Result<(), String>;
}
