//! Requisições HTTP com uma nova tentativa automática e mensagens de erro para o usuário.
//! A mensagem técnica (com URL e detalhes do reqwest) vai só para o log.

use std::time::Duration;

/// Espera antes da segunda tentativa.
const RETRY_DELAY: Duration = Duration::from_secs(3);

/// Converte um erro do reqwest numa frase curta, sem URL. `source` vem com artigo: "a ANA", "o Open-Meteo".
pub fn friendly(source: &str, e: &reqwest::Error) -> String {
    eprintln!("[{source}] {e}");
    let msg = if e.is_timeout() {
        format!("{source} demorou demais para responder.")
    } else if let Some(status) = e.status() {
        if status.is_server_error() {
            format!("{source} está fora do ar ou instável agora (erro {}).", status.as_u16())
        } else {
            format!("{source} recusou o pedido (erro {}).", status.as_u16())
        }
    } else if e.is_connect() || e.is_request() {
        format!("Sem conexão com {source}. Verifique a internet.")
    } else if e.is_decode() || e.is_body() {
        format!("{source} enviou uma resposta incompleta ou inesperada.")
    } else {
        format!("Não foi possível acessar {source}.")
    };
    capitalize(&msg)
}

/// Mensagem para resposta que chegou mas não pôde ser lida (XML/JSON fora do formato).
pub fn unexpected(source: &str, detail: impl std::fmt::Display) -> String {
    eprintln!("[{source}] resposta inesperada: {detail}");
    capitalize(&format!("{source} enviou uma resposta em formato inesperado."))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn retryable(e: &reqwest::Error) -> bool {
    e.is_timeout() || e.is_connect() || e.status().is_some_and(|s| s.is_server_error())
}

/// Envia o pedido montado por `build`; em erro de servidor, timeout ou conexão, tenta mais uma vez.
pub async fn send(
    source: &str,
    build: impl Fn() -> reqwest::RequestBuilder,
) -> Result<reqwest::Response, String> {
    let attempt = || async { build().send().await.and_then(|r| r.error_for_status()) };
    match attempt().await {
        Ok(r) => Ok(r),
        Err(e) if retryable(&e) => {
            eprintln!("[{source}] {e}; tentando de novo em {}s", RETRY_DELAY.as_secs());
            tokio::time::sleep(RETRY_DELAY).await;
            attempt().await.map_err(|e| friendly(source, &e))
        }
        Err(e) => Err(friendly(source, &e)),
    }
}

/// Conexão marcada como limitada no Windows (franquia, celular como roteador)?
#[cfg(windows)]
pub fn metered() -> bool {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    NetworkInformation::GetInternetConnectionProfile()
        .and_then(|p| p.GetConnectionCost())
        .and_then(|c| c.NetworkCostType())
        .is_ok_and(|t| t == NetworkCostType::Fixed || t == NetworkCostType::Variable)
}

#[cfg(all(desktop, not(windows)))]
pub fn metered() -> bool {
    false
}

/// Cliente com timeout e o User-Agent do app.
pub fn client(timeout_secs: u64) -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("Fluvia/0.2 (widget de clima para desktop)")
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// Servidor local que responde `status` a toda conexão; devolve a URL e o contador de pedidos.
    fn fake_server(status: &'static str) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/ServiceANA.asmx?codEstacao=1", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut s = stream;
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                counter.fetch_add(1, Ordering::SeqCst);
                let _ = write!(s, "HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            }
        });
        (url, hits)
    }

    #[test]
    fn erro_500_tenta_de_novo_e_mensagem_sem_url() {
        let (url, hits) = fake_server("500 Internal Server Error");
        let client = client(5);
        let err = tauri::async_runtime::block_on(send("a ANA", || client.get(&url))).unwrap_err();
        assert_eq!(hits.load(Ordering::SeqCst), 2, "deve tentar duas vezes");
        assert_eq!(err, "A ANA está fora do ar ou instável agora (erro 500).");
        assert!(!err.contains("http"), "não pode mostrar URL: {err}");
    }

    #[test]
    fn erro_404_nao_tenta_de_novo() {
        let (url, hits) = fake_server("404 Not Found");
        let client = client(5);
        let err = tauri::async_runtime::block_on(send("a ANA", || client.get(&url))).unwrap_err();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(err, "A ANA recusou o pedido (erro 404).");
    }

    #[test]
    fn sem_conexao() {
        // Porta fechada: conexão recusada.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let client = client(5);
        let url = format!("http://127.0.0.1:{port}/");
        let err = tauri::async_runtime::block_on(send("o serviço de previsão (Open-Meteo)", || client.get(&url))).unwrap_err();
        assert_eq!(err, "Sem conexão com o serviço de previsão (Open-Meteo). Verifique a internet.");
    }
}