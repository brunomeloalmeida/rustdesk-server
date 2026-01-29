use hbb_common::{
    anyhow::anyhow,
    log,
    protobuf::Message as _,
    rendezvous_proto::*,
    tokio::{
        self,
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        time::{timeout, Duration},
    },
    ResultType,
};

const SERVER_ADDR: &str = "127.0.0.1:21116";
const TIMEOUT_SECS: u64 = 5;

// Cores ANSI para output
const GREEN: &str = "\x1b[32m";
const RED: &str = "\x1b[31m";
const YELLOW: &str = "\x1b[33m";
const BLUE: &str = "\x1b[34m";
const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";

#[derive(Debug)]
struct TestResult {
    passed: bool,
    description: String,
    details: String,
}

/// Envia uma mensagem RendezvousMessage via TCP seguindo o protocolo RustDesk BytesCodec
async fn send_message(stream: &mut TcpStream, msg: &RendezvousMessage) -> ResultType<()> {
    let bytes = msg.write_to_bytes()?;
    let len = bytes.len();
    
    // Codificar tamanho usando o formato BytesCodec
    // 2 bits inferiores indicam número de bytes do header - 1
    // Restante dos bits contêm o tamanho
    if len <= 0x3F {
        // 1 byte header: tamanho até 63
        stream.write_u8((len << 2) as u8).await?;
    } else if len <= 0x3FFF {
        // 2 bytes header: tamanho até 16383
        let encoded = ((len << 2) | 1) as u16;
        stream.write_u16_le(encoded).await?;
    } else if len <= 0x3FFFFF {
        // 3 bytes header: tamanho até 4194303
        let encoded = ((len << 2) | 2) as u32;
        stream.write_u8((encoded & 0xFF) as u8).await?;
        stream.write_u8(((encoded >> 8) & 0xFF) as u8).await?;
        stream.write_u8(((encoded >> 16) & 0xFF) as u8).await?;
    } else {
        // 4 bytes header: tamanho até 1073741823
        let encoded = ((len << 2) | 3) as u32;
        stream.write_u32_le(encoded).await?;
    }
    
    // Enviar a mensagem
    stream.write_all(&bytes).await?;
    stream.flush().await?;
    
    Ok(())
}

/// Recebe uma mensagem RendezvousMessage via TCP seguindo o protocolo RustDesk BytesCodec
async fn receive_message(stream: &mut TcpStream) -> ResultType<RendezvousMessage> {
    // Ler primeiro byte para determinar o tamanho do header
    let first_byte = stream.read_u8().await?;
    let head_len = ((first_byte & 0x3) + 1) as usize;
    
    // Ler resto do header se necessário
    let mut len_bytes = vec![first_byte];
    if head_len > 1 {
        for _ in 1..head_len {
            len_bytes.push(stream.read_u8().await?);
        }
    }
    
    // Decodificar tamanho
    let mut len = len_bytes[0] as usize;
    if head_len > 1 {
        len |= (len_bytes[1] as usize) << 8;
    }
    if head_len > 2 {
        len |= (len_bytes[2] as usize) << 16;
    }
    if head_len > 3 {
        len |= (len_bytes[3] as usize) << 24;
    }
    len >>= 2;
    
    if len > 1024 * 1024 {
        return Err(anyhow!("Mensagem muito grande").into());
    }
    
    // Ler a mensagem
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await?;
    
    // Deserializar
    let msg = RendezvousMessage::parse_from_bytes(&buf)?;
    Ok(msg)
}

/// Testa autenticação com credenciais específicas
async fn test_auth(
    token: &str,
    username: &str,
    password: &str,
) -> ResultType<AuthResponse> {
    let mut stream = timeout(
        Duration::from_secs(TIMEOUT_SECS),
        TcpStream::connect(SERVER_ADDR),
    )
    .await??;
    
    log::debug!("Conectado ao servidor {}", SERVER_ADDR);
    
    // Criar e enviar AuthRequest
    let mut msg = RendezvousMessage::new();
    msg.set_auth_request(AuthRequest {
        token: token.to_string(),
        username: username.to_string(),
        password: password.to_string(),
        ..Default::default()
    });
    
    send_message(&mut stream, &msg).await?;
    log::debug!("AuthRequest enviado");
    
    // Receber resposta
    let response = timeout(
        Duration::from_secs(TIMEOUT_SECS),
        receive_message(&mut stream),
    )
    .await??;
    
    // Extrair AuthResponse
    if let Some(rendezvous_message::Union::AuthResponse(auth_resp)) = response.union {
        log::debug!("AuthResponse recebido: {:?}", auth_resp.result);
        Ok(auth_resp)
    } else {
        Err(anyhow!("Resposta não é AuthResponse").into())
    }
}

/// Testa RegisterPk sem autenticação prévia
async fn test_register_pk_without_auth() -> ResultType<RegisterPkResponse> {
    let mut stream = timeout(
        Duration::from_secs(TIMEOUT_SECS),
        TcpStream::connect(SERVER_ADDR),
    )
    .await??;
    
    // Criar e enviar RegisterPk diretamente
    let mut msg = RendezvousMessage::new();
    let uuid_bytes: Vec<u8> = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let pk_bytes: Vec<u8> = vec![0u8; 32];
    msg.set_register_pk(RegisterPk {
        id: "test_peer_123".to_string(),
        uuid: uuid_bytes.into(),
        pk: pk_bytes.into(),
        old_id: String::new(),
        ..Default::default()
    });
    
    send_message(&mut stream, &msg).await?;
    log::debug!("RegisterPk enviado sem autenticação");
    
    // Receber resposta
    let response = timeout(
        Duration::from_secs(TIMEOUT_SECS),
        receive_message(&mut stream),
    )
    .await??;
    
    // Extrair RegisterPkResponse
    if let Some(rendezvous_message::Union::RegisterPkResponse(reg_resp)) = response.union {
        Ok(reg_resp)
    } else {
        Err(anyhow!("Resposta não é RegisterPkResponse").into())
    }
}

/// Testa RegisterPk APÓS autenticação bem-sucedida
async fn test_register_pk_with_auth() -> ResultType<(AuthResponse, RegisterPkResponse)> {
    let mut stream = timeout(
        Duration::from_secs(TIMEOUT_SECS),
        TcpStream::connect(SERVER_ADDR),
    )
    .await??;
    
    // Passo 1: Autenticar
    let mut auth_msg = RendezvousMessage::new();
    auth_msg.set_auth_request(AuthRequest {
        token: "TOKEN_TESTE_123".to_string(),
        username: "admin".to_string(),
        password: "senha123".to_string(),
        ..Default::default()
    });
    
    send_message(&mut stream, &auth_msg).await?;
    let auth_response = receive_message(&mut stream).await?;
    
    let auth_resp = if let Some(rendezvous_message::Union::AuthResponse(ar)) = auth_response.union {
        ar
    } else {
        return Err(anyhow!("Esperava AuthResponse").into());
    };
    
    // Passo 2: Enviar RegisterPk na mesma conexão
    let mut reg_msg = RendezvousMessage::new();
    let uuid_bytes: Vec<u8> = vec![10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160];
    let pk_bytes: Vec<u8> = vec![1u8; 32];
    reg_msg.set_register_pk(RegisterPk {
        id: "test_peer_456".to_string(),
        uuid: uuid_bytes.into(),
        pk: pk_bytes.into(),
        old_id: String::new(),
        ..Default::default()
    });
    
    send_message(&mut stream, &reg_msg).await?;
    log::debug!("RegisterPk enviado após autenticação");
    
    let reg_response = timeout(
        Duration::from_secs(TIMEOUT_SECS),
        receive_message(&mut stream),
    )
    .await??;
    
    let reg_resp = if let Some(rendezvous_message::Union::RegisterPkResponse(rr)) = reg_response.union {
        rr
    } else {
        return Err(anyhow!("Esperava RegisterPkResponse").into());
    };
    
    Ok((auth_resp, reg_resp))
}

fn print_test_header(num: usize, description: &str) {
    println!("\n{}{}Teste {}: {}{}",
        BOLD, BLUE, num, description, RESET);
}

fn print_test_params(params: &[(&str, &str)]) {
    for (key, value) in params {
        println!("  {}: {}", key, value);
    }
}

fn print_result(passed: bool, message: &str) {
    let (symbol, color) = if passed {
        ("✅", GREEN)
    } else {
        ("❌", RED)
    };
    println!("{}{} {}{}", color, symbol, message, RESET);
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> ResultType<()> {
    // Inicializar logger
    env_logger::builder()
        .filter_level(log::LevelFilter::Info)
        .init();
    
    println!("\n{}{}🧪 TESTE DE AUTENTICAÇÃO DO RUSTDESK SERVER{}", 
        BOLD, YELLOW, RESET);
    println!("{}Servidor: {}{}\n", BOLD, SERVER_ADDR, RESET);
    
    let mut results = Vec::new();
    
    // ========== TESTE 1: Autenticação com sucesso ==========
    print_test_header(1, "Autenticação com credenciais válidas");
    print_test_params(&[
        ("Token", "TOKEN_TESTE_123"),
        ("Username", "admin"),
        ("Password", "senha123"),
    ]);
    
    match test_auth("TOKEN_TESTE_123", "admin", "senha123").await {
        Ok(resp) => {
            let passed = resp.result.enum_value_or_default() == auth_response::Result::OK;
            let msg = format!("AuthResponse: {:?} - {}", 
                resp.result.enum_value_or_default(), resp.message);
            print_result(passed, &msg);
            results.push(TestResult {
                passed,
                description: "Autenticação válida".to_string(),
                details: msg,
            });
        }
        Err(e) => {
            print_result(false, &format!("ERRO: {}", e));
            results.push(TestResult {
                passed: false,
                description: "Autenticação válida".to_string(),
                details: format!("Erro: {}", e),
            });
        }
    }
    
    // ========== TESTE 2: Token inválido ==========
    print_test_header(2, "Autenticação com token inválido");
    print_test_params(&[
        ("Token", "TOKEN_INVALIDO_XYZ"),
        ("Username", "admin"),
        ("Password", "senha123"),
    ]);
    
    match test_auth("TOKEN_INVALIDO_XYZ", "admin", "senha123").await {
        Ok(resp) => {
            let passed = resp.result.enum_value_or_default() == auth_response::Result::INVALID_TOKEN;
            let msg = format!("AuthResponse: {:?} - {}", 
                resp.result.enum_value_or_default(), resp.message);
            print_result(passed, &msg);
            results.push(TestResult {
                passed,
                description: "Token inválido detectado".to_string(),
                details: msg,
            });
        }
        Err(e) => {
            print_result(false, &format!("ERRO: {}", e));
            results.push(TestResult {
                passed: false,
                description: "Token inválido detectado".to_string(),
                details: format!("Erro: {}", e),
            });
        }
    }
    
    // ========== TESTE 3: Senha incorreta ==========
    print_test_header(3, "Autenticação com senha incorreta");
    print_test_params(&[
        ("Token", "TOKEN_TESTE_123"),
        ("Username", "admin"),
        ("Password", "senha_errada"),
    ]);
    
    match test_auth("TOKEN_TESTE_123", "admin", "senha_errada").await {
        Ok(resp) => {
            let passed = resp.result.enum_value_or_default() == auth_response::Result::INVALID_CREDENTIALS;
            let msg = format!("AuthResponse: {:?} - {}", 
                resp.result.enum_value_or_default(), resp.message);
            print_result(passed, &msg);
            results.push(TestResult {
                passed,
                description: "Credenciais inválidas detectadas".to_string(),
                details: msg,
            });
        }
        Err(e) => {
            print_result(false, &format!("ERRO: {}", e));
            results.push(TestResult {
                passed: false,
                description: "Credenciais inválidas detectadas".to_string(),
                details: format!("Erro: {}", e),
            });
        }
    }
    
    // ========== TESTE 4: Usuário inexistente ==========
    print_test_header(4, "Autenticação com usuário inexistente");
    print_test_params(&[
        ("Token", "TOKEN_TESTE_123"),
        ("Username", "usuario_inexistente"),
        ("Password", "senha123"),
    ]);
    
    match test_auth("TOKEN_TESTE_123", "usuario_inexistente", "senha123").await {
        Ok(resp) => {
            let passed = resp.result.enum_value_or_default() == auth_response::Result::INVALID_CREDENTIALS;
            let msg = format!("AuthResponse: {:?} - {}", 
                resp.result.enum_value_or_default(), resp.message);
            print_result(passed, &msg);
            results.push(TestResult {
                passed,
                description: "Usuário inexistente detectado".to_string(),
                details: msg,
            });
        }
        Err(e) => {
            print_result(false, &format!("ERRO: {}", e));
            results.push(TestResult {
                passed: false,
                description: "Usuário inexistente detectado".to_string(),
                details: format!("Erro: {}", e),
            });
        }
    }
    
    // ========== TESTE 5: RegisterPk sem autenticação ==========
    print_test_header(5, "RegisterPk sem autenticação prévia");
    print_test_params(&[
        ("Ação", "Enviar RegisterPk diretamente"),
    ]);
    
    match test_register_pk_without_auth().await {
        Ok(resp) => {
            let passed = resp.result.enum_value_or_default() == register_pk_response::Result::SERVER_ERROR;
            let msg = format!("RegisterPkResponse: {:?}", resp.result.enum_value_or_default());
            print_result(passed, &msg);
            results.push(TestResult {
                passed,
                description: "RegisterPk bloqueado sem autenticação".to_string(),
                details: msg,
            });
        }
        Err(e) => {
            print_result(false, &format!("ERRO: {}", e));
            results.push(TestResult {
                passed: false,
                description: "RegisterPk bloqueado sem autenticação".to_string(),
                details: format!("Erro: {}", e),
            });
        }
    }
    
    // ========== TESTE 6: RegisterPk após autenticação ==========
    print_test_header(6, "RegisterPk após autenticação bem-sucedida");
    print_test_params(&[
        ("Passo 1", "Autenticar com credenciais válidas"),
        ("Passo 2", "Enviar RegisterPk na mesma conexão"),
    ]);
    
    match test_register_pk_with_auth().await {
        Ok((auth_resp, reg_resp)) => {
            let auth_ok = auth_resp.result.enum_value_or_default() == auth_response::Result::OK;
            let reg_ok = reg_resp.result.enum_value_or_default() == register_pk_response::Result::OK;
            let passed = auth_ok && reg_ok;
            
            let msg = format!(
                "Auth: {:?}, RegisterPk: {:?}",
                auth_resp.result.enum_value_or_default(),
                reg_resp.result.enum_value_or_default()
            );
            print_result(passed, &msg);
            results.push(TestResult {
                passed,
                description: "RegisterPk permitido após autenticação".to_string(),
                details: msg,
            });
        }
        Err(e) => {
            print_result(false, &format!("ERRO: {}", e));
            results.push(TestResult {
                passed: false,
                description: "RegisterPk permitido após autenticação".to_string(),
                details: format!("Erro: {}", e),
            });
        }
    }
    
    // ========== RESUMO ==========
    println!("\n{}{}{}",
        BOLD, "=".repeat(60), RESET);
    println!("{}{}RESUMO DOS TESTES{}", BOLD, YELLOW, RESET);
    println!("{}{}", BOLD, "=".repeat(60));
    
    let total = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    
    for (i, result) in results.iter().enumerate() {
        let (symbol, color) = if result.passed {
            ("✅", GREEN)
        } else {
            ("❌", RED)
        };
        println!("{}{} Teste {}: {}{}", 
            color, symbol, i + 1, result.description, RESET);
    }
    
    println!("{}", "=".repeat(60));
    
    if passed == total {
        println!("{}{}{}/{} testes passaram {}✅{}",
            BOLD, GREEN, passed, total, RESET, RESET);
    } else {
        println!("{}{}{}/{} testes passaram {}❌{}",
            BOLD, RED, passed, total, RESET, RESET);
    }
    
    println!("{}{}\n", BOLD, "=".repeat(60));
    
    Ok(())
}
