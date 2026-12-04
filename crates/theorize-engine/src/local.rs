//! Local endpoints for the engine and the Jupyter host channel.
//!
//! On Unix they are Unix sockets at the given path. On Windows they are loopback TCP
//! ports, and the "path" is a file holding the address (`127.0.0.1:port`): clients read
//! it, then connect. Either way, clients must also present the token from
//! `.theorize/engine.token`.

use std::io;
use std::path::Path;

#[cfg(unix)]
mod imp {
    use super::*;

    pub type Stream = tokio::net::UnixStream;
    pub type SyncStream = std::os::unix::net::UnixStream;

    pub struct Listener(tokio::net::UnixListener);

    impl Listener {
        pub async fn accept(&self) -> io::Result<Stream> {
            self.0.accept().await.map(|(s, _)| s)
        }
    }

    pub fn bind(path: &Path) -> io::Result<Listener> {
        let _ = std::fs::remove_file(path);
        tokio::net::UnixListener::bind(path).map(Listener)
    }

    pub async fn connect(path: &Path) -> io::Result<Stream> {
        tokio::net::UnixStream::connect(path).await
    }

    pub struct SyncListener(std::os::unix::net::UnixListener);

    impl SyncListener {
        pub fn incoming(&self) -> impl Iterator<Item = io::Result<SyncStream>> + '_ {
            self.0.incoming()
        }
    }

    pub fn bind_sync(path: &Path) -> io::Result<SyncListener> {
        let _ = std::fs::remove_file(path);
        std::os::unix::net::UnixListener::bind(path).map(SyncListener)
    }

    /// What a client should connect to, as written for other processes (Python kernels).
    pub fn describe(path: &Path) -> String {
        path.display().to_string()
    }
}

#[cfg(not(unix))]
mod imp {
    use super::*;
    use std::net::SocketAddr;

    pub type Stream = tokio::net::TcpStream;
    pub type SyncStream = std::net::TcpStream;

    pub struct Listener(tokio::net::TcpListener);

    impl Listener {
        pub async fn accept(&self) -> io::Result<Stream> {
            self.0.accept().await.map(|(s, _)| s)
        }
    }

    fn publish(path: &Path, addr: SocketAddr) -> io::Result<()> {
        std::fs::write(path, addr.to_string())
    }

    fn read_addr(path: &Path) -> io::Result<SocketAddr> {
        std::fs::read_to_string(path)?
            .trim()
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e}")))
    }

    pub fn bind(path: &Path) -> io::Result<Listener> {
        let std = std::net::TcpListener::bind("127.0.0.1:0")?;
        std.set_nonblocking(true)?;
        publish(path, std.local_addr()?)?;
        tokio::net::TcpListener::from_std(std).map(Listener)
    }

    pub async fn connect(path: &Path) -> io::Result<Stream> {
        tokio::net::TcpStream::connect(read_addr(path)?).await
    }

    pub struct SyncListener(std::net::TcpListener);

    impl SyncListener {
        pub fn incoming(&self) -> impl Iterator<Item = io::Result<SyncStream>> + '_ {
            self.0.incoming()
        }
    }

    pub fn bind_sync(path: &Path) -> io::Result<SyncListener> {
        let l = std::net::TcpListener::bind("127.0.0.1:0")?;
        publish(path, l.local_addr()?)?;
        Ok(SyncListener(l))
    }

    pub fn describe(path: &Path) -> String {
        match read_addr(path) {
            Ok(a) => format!("tcp:{a}"),
            Err(_) => path.display().to_string(),
        }
    }
}

pub use imp::*;
