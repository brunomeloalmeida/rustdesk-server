use async_trait::async_trait;
use hbb_common::{log, ResultType};
use sqlx::{
    sqlite::SqliteConnectOptions, ConnectOptions, Connection, Error as SqlxError, SqliteConnection, Row,
};
use std::{ops::DerefMut, str::FromStr};
//use sqlx::postgres::PgPoolOptions;
//use sqlx::mysql::MySqlPoolOptions;

type Pool = deadpool::managed::Pool<DbPool>;

pub struct DbPool {
    url: String,
}

#[async_trait]
impl deadpool::managed::Manager for DbPool {
    type Type = SqliteConnection;
    type Error = SqlxError;
    async fn create(&self) -> Result<SqliteConnection, SqlxError> {
        let mut opt = SqliteConnectOptions::from_str(&self.url).unwrap();
        opt.log_statements(log::LevelFilter::Debug);
        SqliteConnection::connect_with(&opt).await
    }
    async fn recycle(
        &self,
        obj: &mut SqliteConnection,
    ) -> deadpool::managed::RecycleResult<SqlxError> {
        Ok(obj.ping().await?)
    }
}

#[derive(Clone)]
pub struct Database {
    pool: Pool,
}

#[derive(Default)]
pub struct Peer {
    pub guid: Vec<u8>,
    pub id: String,
    pub uuid: Vec<u8>,
    pub pk: Vec<u8>,
    pub user: Option<Vec<u8>>,
    pub info: String,
    pub status: Option<i64>,
}

#[derive(Default)]
pub struct Usuario {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
    pub client: Option<String>,
    pub token_cliente: Option<String>,
    pub active: bool,
    pub created_at: Option<String>,
    pub last_login: Option<String>,
}

#[derive(Default)]
pub struct TokenCliente {
    pub id: i64,
    pub token: String,
    pub client_name: String,
    pub active: bool,
    pub created_at: Option<String>,
}

impl Database {
    pub async fn new(url: &str) -> ResultType<Database> {
        if !std::path::Path::new(url).exists() {
            std::fs::File::create(url).ok();
        }
        let n: usize = std::env::var("MAX_DATABASE_CONNECTIONS")
            .unwrap_or_else(|_| "1".to_owned())
            .parse()
            .unwrap_or(1);
        log::debug!("MAX_DATABASE_CONNECTIONS={}", n);
        let pool = Pool::new(
            DbPool {
                url: url.to_owned(),
            },
            n,
        );
        let _ = pool.get().await?; // test
        let db = Database { pool };
        db.create_tables().await?;
        Ok(db)
    }

    async fn create_tables(&self) -> ResultType<()> {
        sqlx::query(
            "
            create table if not exists peer (
                guid blob primary key not null,
                id varchar(100) not null,
                uuid blob not null,
                pk blob not null,
                created_at datetime not null default(current_timestamp),
                user blob,
                status tinyint,
                note varchar(300),
                info text not null
            ) without rowid;
            create unique index if not exists index_peer_id on peer (id);
            create index if not exists index_peer_user on peer (user);
            create index if not exists index_peer_created_at on peer (created_at);
            create index if not exists index_peer_status on peer (status);
        "
        )
        .execute(self.pool.get().await?.deref_mut())
        .await?;

        sqlx::query(
            "
            create table if not exists usuarios (
                id integer primary key autoincrement,
                username text unique not null,
                password_hash text not null,
                client text,
                token_cliente text,
                active boolean default 1,
                created_at datetime not null default(current_timestamp),
                last_login datetime
            );
            create unique index if not exists index_usuarios_username on usuarios (username);
            create index if not exists index_usuarios_token on usuarios (token_cliente);
            create index if not exists index_usuarios_active on usuarios (active);

            create table if not exists tokens_clientes (
                id integer primary key autoincrement,
                token text unique not null,
                client_name text not null,
                active boolean default 1,
                created_at datetime not null default(current_timestamp)
            );
            create unique index if not exists index_tokens_token on tokens_clientes (token);

            create table if not exists logs_conexao (
                id integer primary key autoincrement,
                username text,
                peer_id text,
                ip_origem text,
                timestamp_inicio datetime not null default(current_timestamp),
                timestamp_fim datetime,
                duracao_segundos integer
            );
            create index if not exists index_logs_username on logs_conexao (username);
            create index if not exists index_logs_timestamp on logs_conexao (timestamp_inicio);
        "
        )
        .execute(self.pool.get().await?.deref_mut())
        .await?;
        Ok(())
    }

    pub async fn get_peer(&self, id: &str) -> ResultType<Option<Peer>> {
        let result = sqlx::query(
            "select guid, id, uuid, pk, user, status, info from peer where id = ?"
        )
        .bind(id)
        .fetch_optional(self.pool.get().await?.deref_mut())
        .await?;

        match result {
            Some(row) => Ok(Some(Peer {
                guid: row.try_get("guid")?,
                id: row.try_get("id")?,
                uuid: row.try_get("uuid")?,
                pk: row.try_get("pk")?,
                user: row.try_get("user").ok(),
                status: row.try_get("status").ok(),
                info: row.try_get("info")?,
            })),
            None => Ok(None),
        }
    }

    pub async fn insert_peer(
        &self,
        id: &str,
        uuid: &[u8],
        pk: &[u8],
        info: &str,
    ) -> ResultType<Vec<u8>> {
        let guid = uuid::Uuid::new_v4().as_bytes().to_vec();
        sqlx::query(
            "insert into peer(guid, id, uuid, pk, info) values(?, ?, ?, ?, ?)"
        )
        .bind(&guid)
        .bind(id)
        .bind(uuid)
        .bind(pk)
        .bind(info)
        .execute(self.pool.get().await?.deref_mut())
        .await?;
        Ok(guid)
    }

    pub async fn update_pk(
        &self,
        guid: &Vec<u8>,
        id: &str,
        pk: &[u8],
        info: &str,
    ) -> ResultType<()> {
        sqlx::query(
            "update peer set id=?, pk=?, info=? where guid=?"
        )
        .bind(id)
        .bind(pk)
        .bind(info)
        .bind(guid)
        .execute(self.pool.get().await?.deref_mut())
        .await?;
        Ok(())
    }

    pub async fn validate_token(&self, token: &str) -> ResultType<bool> {
        let result = sqlx::query_scalar::<_, i64>(
            "SELECT active FROM tokens_clientes WHERE token = ?"
        )
        .bind(token)
        .fetch_optional(self.pool.get().await?.deref_mut())
        .await?;

        Ok(result.map(|active| active == 1).unwrap_or(false))
    }

    /// Autentica um usuário com username e password
    /// Retorna Ok(true) se credenciais válidas, Ok(false) se inválidas
    pub async fn authenticate_user(&self, username: &str, password: &str) -> ResultType<bool> {
        let result = sqlx::query(
            "SELECT password_hash, active FROM usuarios WHERE username = ?"
        )
        .bind(username)
        .fetch_optional(self.pool.get().await?.deref_mut())
        .await?;

        match result {
            Some(row) => {
                let password_hash: String = row.try_get("password_hash")?;
                let active: i64 = row.try_get("active")?;
                
                if active == 1 {
                    // Verifica a senha usando bcrypt
                    match bcrypt::verify(password, &password_hash) {
                        Ok(valid) => Ok(valid),
                        Err(e) => {
                            log::error!("Erro ao verificar senha: {}", e);
                            Ok(false)
                        }
                    }
                } else {
                    log::warn!("Tentativa de login com usuário inativo: {}", username);
                    Ok(false)
                }
            }
            None => {
                log::warn!("Tentativa de login com usuário inexistente: {}", username);
                Ok(false)
            }
        }
    }

    /// Atualiza o último login de um usuário
    pub async fn update_last_login(&self, username: &str) -> ResultType<()> {
        sqlx::query(
            "UPDATE usuarios SET last_login = CURRENT_TIMESTAMP WHERE username = ?"
        )
        .bind(username)
        .execute(self.pool.get().await?.deref_mut())
        .await?;
        Ok(())
    }

    /// Registra início de uma conexão
    pub async fn log_connection_start(
        &self,
        username: &str,
        peer_id: &str,
        ip: &str
    ) -> ResultType<i64> {
        let result = sqlx::query(
            "INSERT INTO logs_conexao (username, peer_id, ip_origem) VALUES (?, ?, ?)"
        )
        .bind(username)
        .bind(peer_id)
        .bind(ip)
        .execute(self.pool.get().await?.deref_mut())
        .await?;

        Ok(result.last_insert_rowid())
    }

    /// Registra fim de uma conexão
    pub async fn log_connection_end(&self, log_id: i64) -> ResultType<()> {
        sqlx::query(
            "UPDATE logs_conexao
             SET timestamp_fim = CURRENT_TIMESTAMP,
                 duracao_segundos = (julianday(CURRENT_TIMESTAMP) - julianday(timestamp_inicio)) * 86400
             WHERE id = ?"
        )
        .bind(log_id)
        .execute(self.pool.get().await?.deref_mut())
        .await?;
        Ok(())
    }

    /// Insere um novo usuário (para testes ou script de setup)
    pub async fn insert_user(
        &self,
        username: &str,
        password: &str,
        client: Option<&str>,
        token_cliente: Option<&str>,
    ) -> ResultType<i64> {
        let password_hash = bcrypt::hash(password, bcrypt::DEFAULT_COST)?;

        let result = sqlx::query(
            "INSERT INTO usuarios (username, password_hash, client, token_cliente)
             VALUES (?, ?, ?, ?)"
        )
        .bind(username)
        .bind(password_hash)
        .bind(client)
        .bind(token_cliente)
        .execute(self.pool.get().await?.deref_mut())
        .await?;

        Ok(result.last_insert_rowid())
    }

    /// Insere um novo token de cliente
    pub async fn insert_token(&self, token: &str, client_name: &str) -> ResultType<i64> {
        let result = sqlx::query(
            "INSERT INTO tokens_clientes (token, client_name) VALUES (?, ?)"
        )
        .bind(token)
        .bind(client_name)
        .execute(self.pool.get().await?.deref_mut())
        .await?;

        Ok(result.last_insert_rowid())
    }
}

#[cfg(test)]
mod tests {
    use hbb_common::tokio;
    #[test]
    fn test_insert() {
        insert();
    }

    #[tokio::main(flavor = "multi_thread")]
    async fn insert() {
        let db = super::Database::new("test.sqlite3").await.unwrap();
        let mut jobs = vec![];
        for i in 0..10000 {
            let cloned = db.clone();
            let id = i.to_string();
            let a = tokio::spawn(async move {
                let empty_vec = Vec::new();
                cloned
                    .insert_peer(&id, &empty_vec, &empty_vec, "")
                    .await
                    .unwrap();
            });
            jobs.push(a);
        }
        for i in 0..10000 {
            let cloned = db.clone();
            let id = i.to_string();
            let a = tokio::spawn(async move {
                cloned.get_peer(&id).await.unwrap();
            });
            jobs.push(a);
        }
        hbb_common::futures::future::join_all(jobs).await;
    }
}
