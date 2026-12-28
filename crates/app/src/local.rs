use std::io;
use std::path::{Path, PathBuf};

#[path = "../../client/src/address.rs"]
mod address;
use address::address;

const RUNNING: &str = "subdarak이 이미 켜져 있습니다";

#[cfg(unix)]
pub struct Listener {
    socket: tokio::net::UnixListener,
    path: PathBuf,
}

#[cfg(unix)]
impl Listener {
    pub async fn bind(home: &Path) -> io::Result<Self> {
        let path = address(home);
        match tokio::net::UnixStream::connect(&path).await {
            Ok(_) => return Err(io::Error::other(RUNNING)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => std::fs::remove_file(&path)?,
            Err(e) => return Err(e),
        }
        let socket = tokio::net::UnixListener::bind(&path)?;
        Ok(Self { socket, path })
    }

    pub async fn accept(&mut self) -> io::Result<tokio::net::UnixStream> {
        Ok(self.socket.accept().await?.0)
    }
}

#[cfg(unix)]
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(windows)]
use crate::pipe_windows;
#[cfg(windows)]
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

#[cfg(windows)]
pub struct Listener {
    pipe: NamedPipeServer,
    path: PathBuf,
    rights: Vec<u16>,
}

#[cfg(windows)]
impl Listener {
    pub async fn bind(home: &Path) -> io::Result<Self> {
        let path = address(home);
        let rights = pipe_windows::rights()?;
        let first = pipe_windows::create(
            ServerOptions::new().first_pipe_instance(true),
            &path,
            &rights,
        );
        let pipe = first.map_err(|e| {
            if e.kind() == io::ErrorKind::PermissionDenied {
                io::Error::other(RUNNING)
            } else {
                e
            }
        })?;
        Ok(Self { pipe, path, rights })
    }

    pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
        self.pipe.connect().await?;
        let next = pipe_windows::create(&ServerOptions::new(), &self.path, &self.rights)?;
        Ok(std::mem::replace(&mut self.pipe, next))
    }
}
