#![forbid(unsafe_code)]
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::PathBuf,
    sync::Arc,
};

use ss_engine::{Storage, StorageError};
use ss_render::{Renderer, wgpu};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

struct FileStorage(PathBuf);

impl Storage for FileStorage {
    async fn read_range(&self, name: &str, range: Range<u64>) -> Result<Vec<u8>, StorageError> {
        let err = |e: std::io::Error| StorageError(format!("{name}: {e}"));
        let mut f = File::open(self.0.join(name)).map_err(err)?;
        f.seek(SeekFrom::Start(range.start)).map_err(err)?;
        let mut buf = vec![0; (range.end - range.start) as usize];
        f.read_exact(&mut buf).map_err(err)?;
        Ok(buf)
    }
}

#[derive(Default)]
struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    frames: u32,
    max_frames: Option<u32>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let window = Arc::new(el.create_window(Window::default_attributes().with_title("Split/Second")).unwrap());
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).unwrap();
        let size = window.inner_size();
        let renderer = pollster::block_on(Renderer::new(&instance, surface, size.width, size.height)).expect("renderer");
        println!("GPU initialisé : {:?}, surface {}x{}", renderer.adapter_info, size.width, size.height);
        self.renderer = Some(renderer);
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(s.width, s.height);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(r) = &mut self.renderer {
                    r.render();
                }
                self.frames += 1;
                if self.max_frames.is_some_and(|m| self.frames >= m) {
                    println!("{} images rendues", self.frames);
                    el.exit();
                } else if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    if let Some(arg) = std::env::args().nth(1) {
        let path = PathBuf::from(arg);
        let storage = FileStorage(path.parent().map(PathBuf::from).unwrap_or_default());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match pollster::block_on(ss_engine::read_table(&storage, &name)) {
            Ok(t) => {
                println!("{name}: {} entrées", t.len());
                for e in &t {
                    println!("{:08x} flag={} offset={} stocké={} taille={}", e.hash, e.flag, e.offset, e.stored, e.size);
                }
            }
            Err(e) => eprintln!("{}", e.0),
        }
    }
    let max_frames = std::env::var("SS_FRAMES").ok().and_then(|v| v.parse().ok());
    let el = EventLoop::new().unwrap();
    el.run_app(&mut App { max_frames, ..Default::default() }).unwrap();
}
