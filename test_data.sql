-- Script para popular banco de dados com dados de teste
-- Execute com: sqlite3 db_v2.sqlite3 < test_data.sql

-- Limpar dados antigos (opcional)
DELETE FROM usuarios WHERE username IN ('admin', 'inativo', 'usuario_inexistente');
DELETE FROM tokens_clientes WHERE token IN ('TOKEN_TESTE_123', 'TOKEN_INVALIDO_XYZ');

-- Inserir token válido
INSERT OR REPLACE INTO tokens_clientes (token, client_name, active) 
VALUES ('TOKEN_TESTE_123', 'Prefeitura REVO', 1);

-- Inserir usuário ativo com senha "senha123"
-- Hash gerado com: bcrypt::hash("senha123", 12)
INSERT OR REPLACE INTO usuarios (username, password_hash, client, token_cliente, active)
VALUES ('admin', '$2a$12$WNNwt6bnNlSlthyfIrtrFuCmMbW7DxGWRTDgyRH5xKg.RJq975hQ.', 'Prefeitura REVO', 'TOKEN_TESTE_123', 1);

-- Inserir usuário inativo para teste
INSERT OR REPLACE INTO usuarios (username, password_hash, client, token_cliente, active)
VALUES ('inativo', '$2a$12$WNNwt6bnNlSlthyfIrtrFuCmMbW7DxGWRTDgyRH5xKg.RJq975hQ.', 'Empresa Teste', 'TOKEN_TESTE_123', 0);

-- Verificar dados inseridos
SELECT 'Tokens cadastrados:' as info;
SELECT token, client_name, active FROM tokens_clientes WHERE token LIKE 'TOKEN_TESTE%';

SELECT 'Usuários cadastrados:' as info;
SELECT username, client, token_cliente, active FROM usuarios WHERE username IN ('admin', 'inativo');
