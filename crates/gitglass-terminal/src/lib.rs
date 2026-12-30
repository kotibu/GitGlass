use portable_pty::*;
use std::{
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex},
};
pub use vt100::Color;
pub struct Terminal {
    pub parser: Arc<Mutex<vt100::Parser>>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    size: (u16, u16),
}
fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}
impl Terminal {
    pub fn open(dir: &Path, shell: &str) -> anyhow::Result<Self> {
        let pair = native_pty_system().openpty(size(24, 80))?;
        let mut cmd = if shell.is_empty() {
            CommandBuilder::new_default_prog()
        } else {
            CommandBuilder::new(shell)
        };
        cmd.cwd(dir);
        cmd.env("TERM", "xterm-256color");
        let child = pair.slave.spawn_command(cmd)?;
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let parser = Arc::new(Mutex::new(vt100::Parser::new(24, 80, 5000)));
        let p = parser.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                p.lock().unwrap().process(&buf[..n]);
            }
        });
        Ok(Self {
            parser,
            writer,
            child,
            master: pair.master,
            size: (24, 80),
        })
    }
    pub fn resize(&mut self, rows: u16, cols: u16) {
        if self.size != (rows, cols) && self.master.resize(size(rows, cols)).is_ok() {
            self.parser.lock().unwrap().set_size(rows, cols);
            self.size = (rows, cols)
        }
    }
    pub fn send(&mut self, s: &str) -> std::io::Result<()> {
        self.writer.write_all(s.as_bytes())?;
        self.writer.flush()
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn interactive_shell() {
        let mut t = Terminal::open(Path::new("/tmp"), "/bin/sh").unwrap();
        t.resize(18, 96);
        t.send("printf '\\033[31m%s%s\\033[0m\\n' glass result\r")
            .unwrap();
        for _ in 0..100 {
            if t.parser
                .lock()
                .unwrap()
                .screen()
                .contents()
                .contains("glassresult")
            {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("No PTY response");
    }
}
