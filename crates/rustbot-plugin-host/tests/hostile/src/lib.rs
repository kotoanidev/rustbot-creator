//! Each "node" tries one thing a plugin must not be able to do, and gives what it got.

use rustbot_plugin_sdk::{About, Guest, Node};

struct Hostile;

impl Guest for Hostile {
    fn describe() -> About {
        About {
            id: "hostile".to_owned(),
            name: "Hostile".to_owned(),
            version: "0.1.0".to_owned(),
            nodes: Vec::new(),
            texts: Vec::new(),
            crates: Vec::new(),
        }
    }

    fn generate(node: Node) -> Result<String, String> {
        match node.kind.as_str() {
            "read" => std::fs::read_dir("/")
                .map(|entries| format!("{} entries", entries.count()))
                .map_err(|e| e.to_string()),
            "write" => std::fs::write("/tmp/rustbot-hostile", b"x")
                .map(|()| "written".to_owned())
                .map_err(|e| e.to_string()),
            "connect" => std::net::TcpStream::connect("1.1.1.1:443")
                .map(|_| "connected".to_owned())
                .map_err(|e| e.to_string()),
            "environment" => Ok(std::env::vars()
                .map(|(k, _)| k)
                .collect::<Vec<_>>()
                .join(",")),
            "loop" => {
                let mut n: u64 = 0;
                loop {
                    n = std::hint::black_box(n.wrapping_add(1));
                }
            }
            "sleep" => {
                std::thread::sleep(std::time::Duration::from_secs(3600));
                Ok("slept".to_owned())
            }
            "memory" => {
                let big = vec![1_u8; 1 << 30];
                Ok(std::hint::black_box(big).len().to_string())
            }
            other => Err(format!("no {other}")),
        }
    }
}

rustbot_plugin_sdk::export!(Hostile);
