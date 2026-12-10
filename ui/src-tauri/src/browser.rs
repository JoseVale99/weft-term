use tauri::Url;

fn validated_url(address: &str) -> Result<Url, String> {
    let mut url = Url::parse(address).map_err(|_| "Dirección no válida".to_owned())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Solo se pueden abrir direcciones web HTTP o HTTPS".into());
    }
    // Servers often print their bind address. Browsers need a concrete host.
    let replacement = match url.host_str() {
        Some("0.0.0.0") => Some("127.0.0.1"),
        Some("[::]") => Some("[::1]"),
        _ => None,
    };
    if let Some(host) = replacement {
        url.set_host(Some(host))
            .map_err(|error| error.to_string())?;
    }
    Ok(url)
}

#[tauri::command]
pub async fn open_terminal_url(address: String) -> Result<(), String> {
    crate::background(move || {
        let url = validated_url(&address)?;
        platform::open(url.as_str())
    })
    .await
}

mod platform {
    use std::process::Command;

    #[cfg(target_os = "linux")]
    const OPENER: &str = "xdg-open";
    #[cfg(target_os = "macos")]
    const OPENER: &str = "/usr/bin/open";
    #[cfg(windows)]
    const OPENER: &str = "explorer.exe";

    pub fn open(url: &str) -> Result<(), String> {
        let mut child = Command::new(OPENER)
            .arg(url)
            .spawn()
            .map_err(|error| error.to_string())?;
        // Reap the launcher without blocking the webview or the async runtime.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_only_accepts_web_urls_and_replaces_bind_addresses() {
        assert_eq!(
            validated_url("http://0.0.0.0:8000/path")
                .expect("IPv4")
                .as_str(),
            "http://127.0.0.1:8000/path"
        );
        assert_eq!(
            validated_url("https://[::]:5173/").expect("IPv6").as_str(),
            "https://[::1]:5173/"
        );
        assert_eq!(
            validated_url("http://localhost:8000")
                .expect("localhost")
                .as_str(),
            "http://localhost:8000/"
        );
        for address in [
            "file:///tmp/example",
            "javascript:alert(1)",
            "http://user@localhost/",
        ] {
            assert!(validated_url(address).is_err());
        }
    }
}
