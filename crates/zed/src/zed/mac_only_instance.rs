use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream},
    thread,
    time::Duration,
};

use nix::unistd::getuid;
use release_channel::ReleaseChannel;

const LOCALHOST: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 1);
const CONNECT_TIMEOUT: Duration = Duration::from_millis(10);
const RECEIVE_TIMEOUT: Duration = Duration::from_millis(35);
const SEND_TIMEOUT: Duration = Duration::from_millis(20);
const USER_BLOCK: u16 = 100;

// Zed uses 43737, so Worms starts 1000 ports higher to never answer Zed's
// handshake or claim its port.
const WORMS_BASE_PORT: u16 = 44737;

fn base_port(channel: ReleaseChannel) -> u16 {
    match channel {
        ReleaseChannel::Dev => WORMS_BASE_PORT,
        ReleaseChannel::Preview => WORMS_BASE_PORT + USER_BLOCK,
        ReleaseChannel::Stable => WORMS_BASE_PORT + (2 * USER_BLOCK),
        ReleaseChannel::Nightly => WORMS_BASE_PORT + (3 * USER_BLOCK),
    }
}

fn address() -> SocketAddr {
    // These port numbers are offset by the user ID to avoid conflicts between
    // different users on the same machine. In addition to that the ports for each
    // release channel are spaced out by 100 to avoid conflicts between different
    // users running different release channels on the same machine. This ends up
    // interleaving the ports between different users and different release channels.
    //
    // On macOS user IDs start at 501 and on Linux they start at 1000. The first user
    // on a Mac with ID 501 running a dev channel build will use port 45238, and the
    // second user with ID 502 will use port 45239, and so on. User 501 will use ports
    // 45338, 45438, and 45538 for the preview, stable, and nightly channels,
    // respectively. User 502 will use ports 45339, 45439, and 45539 for the preview,
    // stable, and nightly channels, respectively.
    let port = base_port(*release_channel::RELEASE_CHANNEL);
    let uid = getuid().as_raw();
    // Ensure that the user ID is not too large to avoid overflow when
    // calculating the port number. This seems unlikely but it doesn't
    // hurt to be safe.
    let max_uid = u32::from(u16::MAX) - u32::from(port);
    let wrapped_uid = (uid % max_uid) as u16;
    let user_port = port + wrapped_uid;

    SocketAddr::V4(SocketAddrV4::new(LOCALHOST, user_port))
}

fn instance_handshake(channel: ReleaseChannel) -> &'static str {
    match channel {
        ReleaseChannel::Dev => "Worms Editor Dev Instance Running",
        ReleaseChannel::Nightly => "Worms Editor Nightly Instance Running",
        ReleaseChannel::Preview => "Worms Editor Preview Instance Running",
        ReleaseChannel::Stable => "Worms Editor Stable Instance Running",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsOnlyInstance {
    Yes,
    No,
}

pub fn ensure_only_instance() -> IsOnlyInstance {
    if check_got_handshake() {
        return IsOnlyInstance::No;
    }

    let listener = match TcpListener::bind(address()) {
        Ok(listener) => listener,

        Err(err) => {
            log::warn!("Error binding to single instance port: {err}");
            if check_got_handshake() {
                return IsOnlyInstance::No;
            }

            // Avoid failing to start when some other application by chance already has
            // a claim on the port. This is sub-par as any other instance that gets launched
            // will be unable to communicate with this instance and will duplicate
            log::warn!("Backup handshake request failed, continuing without handshake");
            return IsOnlyInstance::Yes;
        }
    };

    thread::Builder::new()
        .name("EnsureSingleton".to_string())
        .spawn(move || {
            for stream in listener.incoming() {
                let mut stream = match stream {
                    Ok(stream) => stream,
                    Err(_) => return,
                };

                _ = stream.set_nodelay(true);
                _ = stream.set_read_timeout(Some(SEND_TIMEOUT));
                _ = stream
                    .write_all(instance_handshake(*release_channel::RELEASE_CHANNEL).as_bytes());
            }
        })
        .unwrap();

    IsOnlyInstance::Yes
}

fn check_got_handshake() -> bool {
    match TcpStream::connect_timeout(&address(), CONNECT_TIMEOUT) {
        Ok(mut stream) => {
            let handshake = instance_handshake(*release_channel::RELEASE_CHANNEL);
            let mut buf = vec![0u8; handshake.len()];

            stream.set_read_timeout(Some(RECEIVE_TIMEOUT)).unwrap();
            if let Err(err) = stream.read_exact(&mut buf) {
                log::warn!("Connected to single instance port but failed to read: {err}");
                return false;
            }

            if buf == handshake.as_bytes() {
                log::info!("Got instance handshake");
                return true;
            }

            log::warn!("Got wrong instance handshake value");
            false
        }

        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{base_port, instance_handshake};
    use release_channel::ReleaseChannel;

    #[test]
    fn test_instance_detection_is_separate_from_zed() {
        assert_eq!(base_port(ReleaseChannel::Dev), 44737);
        assert_eq!(base_port(ReleaseChannel::Preview), 44837);
        assert_eq!(base_port(ReleaseChannel::Stable), 44937);
        assert_eq!(base_port(ReleaseChannel::Nightly), 45037);

        for channel in ReleaseChannel::ALL {
            let handshake = instance_handshake(channel);
            assert!(handshake.starts_with("Worms Editor "), "{handshake}");
            assert!(!handshake.contains("Zed"), "{handshake}");
        }
        assert_eq!(
            instance_handshake(ReleaseChannel::Stable),
            "Worms Editor Stable Instance Running"
        );
    }
}
