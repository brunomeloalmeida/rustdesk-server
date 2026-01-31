# 🔐 Guia de Autenticação do RustDesk Server Customizado

## ✅ O Que Foi Implementado

### **Servidor (rustdesk-server)**
Sistema completo de autenticação com:
- Banco de dados SQLite com 3 tabelas (usuarios, tokens_clientes, logs_conexao)
- Protocolo Protobuf estendido (AuthRequest/AuthResponse)
- Validação de token + credenciais (bcrypt)
- Auditoria completa de conexões
- **BLOQUEIO TOTAL** de conexões não autenticadas

### **Cliente (rustdesk)**
- Página de login Flutter integrada
- Fluxo de autenticação antes de RegisterPk
- Suporte a username/password

---

## 🔑 **Sobre a Chave do Servidor**

```
eljUrY++xbbrHDN+txr1MirWhhNIK5lPrQHgQW3Cykc=
```

### **O Que É?**
- **Chave pública Ed25519** do servidor
- Armazenada em `id_ed25519.pub`
- Chave privada correspondente em `id_ed25519`

### **Para Que Serve?**
1. **Criptografia**: Protege comunicação cliente ↔ servidor
2. **Identificação**: Cliente verifica que está falando com o servidor correto
3. **Assinatura**: Previne ataques man-in-the-middle

### **NÃO É:**
- ❌ **Não é** senha de autenticação
- ❌ **Não é** token de acesso
- ❌ **Não substitui** login de usuário

**Analogia:** É como o certificado SSL de um site - garante identidade do servidor, mas não autentica usuários.

---

## 🚫 **Por Que Cliente Oficial Funcionava Sem Login?**

### **Problema Original:**
Cliente RustDesk oficial (baixado da internet) conectava sem passar pelo login.

### **Motivos:**
1. **Cliente oficial NÃO tem página de login** customizada
2. **Servidor tinha brechas** nos handlers TCP:
   - PunchHoleRequest ✅ AGORA BLOQUEADO
   - RequestRelay ✅ AGORA BLOQUEADO  
   - TestNat ✅ AGORA BLOQUEADO
   - PunchHoleSent ✅ AGORA BLOQUEADO

### **Como Era Antes:**
```
Cliente Oficial
     ↓
Conecta TCP
     ↓
Envia PunchHoleRequest
     ↓
Servidor processava SEM autenticação ❌
     ↓
Cliente conectava normalmente
```

### **Como É Agora:**
```
Cliente Oficial/Customizado
     ↓
Conecta TCP
     ↓
Envia qualquer mensagem (exceto AuthRequest)
     ↓
Servidor verifica: está autenticado? ❌
     ↓
Servidor FECHA conexão imediatamente 🚫
```

---

## 🔒 **Segurança Implementada**

### **Camadas de Proteção:**

#### 1. **Verificação de Token**
```sql
SELECT active FROM tokens_clientes WHERE token = ?
```
- Token deve existir no banco
- Token deve estar ativo

#### 2. **Autenticação de Usuário**
```sql
SELECT password_hash, active FROM usuarios WHERE username = ?
```
- Senha verificada com bcrypt
- Usuário deve estar ativo

#### 3. **Sessão Autenticada**
- Endereço IP marcado como autenticado
- Armazenado em `AuthenticatedSessions` (in-memory)

#### 4. **Bloqueio Total TCP**
- **TODAS** as mensagens TCP exigem autenticação
- **EXCETO** AuthRequest (senão não consegue autenticar!)

#### 5. **Bloqueio Total UDP**
- RegisterPeer: exige autenticação
- RegisterPk: exige autenticação

---

## 📊 **Fluxo Completo de Conexão**

### **Cliente Customizado (correto):**

```
1. Cliente inicia
        ↓
2. LoginPage: usuário digita username/password
        ↓
3. Cliente envia AuthRequest(token, username, password)
        ↓
4. Servidor valida token → valida credenciais
        ↓
5. Servidor marca IP como autenticado
        ↓
6. Servidor responde AuthResponse(OK)
        ↓
7. Cliente envia RegisterPeer
        ↓
8. Servidor verifica: IP autenticado? ✅
        ↓
9. Servidor permite RegisterPeer
        ↓
10. Cliente envia RegisterPk
        ↓
11. Servidor verifica: IP autenticado? ✅
        ↓
12. Servidor permite RegisterPk
        ↓
13. ✅ CONEXÃO ESTABELECIDA
```

### **Cliente Oficial (bloqueado):**

```
1. Cliente inicia
        ↓
2. Cliente tenta enviar PunchHoleRequest direto
        ↓
3. Servidor verifica: IP autenticado? ❌
        ↓
4. Servidor FECHA conexão
        ↓
5. ❌ CONEXÃO BLOQUEADA
```

---

## 🛠️ **Como Usar o Sistema**

### **1. Configurar Dados de Teste**
```bash
cd /home/brunomelo/projects/rustdesk-server
sqlite3 db_v2.sqlite3 < test_data.sql
```

**Dados criados:**
- Token: `TOKEN_TESTE_123` (Prefeitura REVO)
- Usuário: `admin` / Senha: `senha123`

### **2. Iniciar Servidor**
```bash
cargo run --release --bin hbbs -- -r rustdesk.rcpconsultoria.net:21117
```

### **3. Compilar Cliente Customizado**
```bash
cd /mnt/c/Users/bruno/projects/rustdesk

# Flutter build (desktop Linux)
python3 build.py --flutter --release

# Ou Android
cd flutter && flutter build apk --release
```

### **4. Configurar Cliente Customizado**

**No código (`common.rs` ou config):**
```rust
pub const CLIENT_AUTH_TOKEN: &str = "TOKEN_TESTE_123";
```

**No Flutter (pode ser hardcoded ou input):**
```dart
// Em login_page.dart, já está implementado
// Usuário digita na tela de login
```

### **5. Conectar**
1. Abra o cliente customizado
2. Configure servidor: `rustdesk.rcpconsultoria.net`
3. Configure chave: `eljUrY++xbbrHDN+txr1MirWhhNIK5lPrQHgQW3Cykc=`
4. Tela de login aparece
5. Digite: `admin` / `senha123`
6. ✅ Conectado!

---

## 🧪 **Testar Autenticação**

### **Teste Automatizado:**
```bash
cd /home/brunomelo/projects/rustdesk-server
cargo run --bin test-auth
```

**Testes executados:**
1. ✅ Autenticação válida (admin/senha123)
2. ✅ Token inválido detectado
3. ✅ Senha errada detectada
4. ✅ Usuário inexistente detectado
5. ✅ Usuário inativo detectado
6. ✅ RegisterPk bloqueado sem auth
7. ✅ RegisterPk permitido após auth

### **Teste Manual:**
```bash
# Tentar conectar com cliente oficial (deve falhar)
rustdesk-official --connect ID_REMOTO

# Resultado esperado: Conexão bloqueada/fechada
```

---

## 📝 **Gerenciar Usuários e Tokens**

### **Adicionar Novo Token:**
```sql
INSERT INTO tokens_clientes (token, client_name) 
VALUES ('TOKEN_NOVO_ABC', 'Nome do Cliente');
```

### **Adicionar Novo Usuário:**
```bash
# Via Rust (hash automático)
cargo run --bin hbbs -- --add-user "joao" "senha456" "Cliente ABC" "TOKEN_NOVO_ABC"

# Ou via SQL direto (precisa hash manual)
# Use: https://bcrypt-generator.com/ com cost=12
INSERT INTO usuarios (username, password_hash, client, token_cliente)
VALUES ('joao', '$2a$12$HASH_AQUI', 'Cliente ABC', 'TOKEN_NOVO_ABC');
```

### **Desativar Usuário:**
```sql
UPDATE usuarios SET active = 0 WHERE username = 'joao';
```

### **Desativar Token:**
```sql
UPDATE tokens_clientes SET active = 0 WHERE token = 'TOKEN_NOVO_ABC';
```

### **Ver Logs de Conexão:**
```sql
SELECT 
    username, 
    peer_id, 
    ip_origem,
    datetime(timestamp_inicio) as inicio,
    datetime(timestamp_fim) as fim,
    duracao_segundos
FROM logs_conexao
ORDER BY timestamp_inicio DESC
LIMIT 50;
```

---

## 🚀 **Deploy em Produção**

### **1. Docker Compose:**
```bash
# Usar docker-compose.custom.yml
cd /home/brunomelo/projects/rustdesk-server
docker-compose -f docker-compose.custom.yml up -d
```

### **2. Configurar Domínio:**
- DNS: `rustdesk.rcpconsultoria.net` → IP do VPS
- Portas abertas: 21115, 21116, 21117, 21118, 21119

### **3. Backup do Banco:**
```bash
# Backup diário
cp db_v2.sqlite3 backup/db_v2_$(date +%Y%m%d).sqlite3
```

### **4. Monitoramento:**
```bash
# Ver logs do servidor
docker-compose logs -f hbbs

# Ver tentativas de acesso bloqueadas
tail -f logs/hbbs.log | grep "sem autenticação"
```

---

## ⚠️ **Importante**

### **Cliente Customizado É Obrigatório**
- ❌ **Cliente oficial** RustDesk da internet **NÃO FUNCIONA**
- ✅ **Precisa compilar** seu cliente customizado
- ✅ Cliente tem a página de login integrada

### **Distribuir Cliente:**
1. Compile cliente customizado
2. Distribua executável (.exe, .apk, .deb, etc)
3. Configure servidor e chave pré-instalados
4. Usuários fazem login na primeira execução

### **Segurança:**
- ✅ Senhas com bcrypt cost=12
- ✅ Tokens únicos por cliente
- ✅ Auditoria completa
- ✅ Controle de usuários ativos/inativos
- ⚠️ **Recomendado:** Adicionar rate limiting para prevenir brute force

---

## 📚 **Arquivos Importantes**

### **Servidor:**
- `src/database.rs` - Lógica do banco de dados
- `src/rendezvous_server.rs` - Handler de mensagens (LINHA 583: bloqueio TCP)
- `libs/hbb_common/protos/rendezvous.proto` - Protocolo Protobuf
- `test_data.sql` - Dados de teste
- `db_v2.sqlite3` - Banco de dados

### **Cliente:**
- `flutter/lib/pages/login_page.dart` - Página de login
- `src/rendezvous_mediator.rs` - Cliente de autenticação
- `FLUTTER_LOGIN_INTEGRATION.md` - Guia de integração

---

## 🆘 **Troubleshooting**

### **Problema: Cliente customizado não mostra login**
- Verificar se `LoginPage` está configurada como home no `main.dart`
- Verificar se usuário já está autenticado (limpar cache)

### **Problema: "Token inválido"**
- Verificar se token existe: `SELECT * FROM tokens_clientes WHERE token = '...'`
- Verificar se token está ativo: `active = 1`

### **Problema: "Credenciais inválidas"**
- Verificar se usuário existe: `SELECT * FROM usuarios WHERE username = '...'`
- Verificar se usuário está ativo: `active = 1`
- Tentar resetar senha com novo hash bcrypt

### **Problema: Conexão cai imediatamente**
- ✅ **NORMAL!** Cliente oficial sempre será bloqueado
- Solução: Usar cliente customizado compilado

---

## 📞 **Suporte**

Logs para debug:
```bash
# Servidor
export RUST_LOG=debug
cargo run --bin hbbs

# Cliente  
export RUST_LOG=debug
./rustdesk-custom
```

Verificar autenticação:
```bash
# Ver IPs autenticados (no código)
# AuthenticatedSessions é in-memory
# Para persistir, pode-se adicionar tabela no banco
```

---

**Última atualização:** 30 de Janeiro de 2026
**Versão:** 2.0.0-custom
