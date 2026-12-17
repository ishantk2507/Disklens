use crate::models::FileRecord;

use rusqlite::{Connection, params};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::UNIX_EPOCH;

pub enum WriteMessage {
    Directory {
        path: PathBuf,
        records: Vec<FileRecord>,
    },
    Finish,
}

pub fn write_index(
    db_path: PathBuf,
    receiver: Receiver<WriteMessage>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut conn = Connection::open(db_path)?;

    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS directories (
            path TEXT PRIMARY KEY
        );

        CREATE TABLE IF NOT EXISTS files (
            path TEXT PRIMARY KEY,
            parent_path TEXT NOT NULL,
            size INTEGER NOT NULL,
            modified_at INTEGER
        );

        CREATE INDEX IF NOT EXISTS idx_size ON files(size);
        CREATE INDEX IF NOT EXISTS idx_parent ON files(parent_path);
        ",
    )?;

    let tx = conn.transaction()?;

    // Replace the previous index.
    tx.execute("DELETE FROM files", [])?;
    tx.execute("DELETE FROM directories", [])?;

    let mut finished = false;

    {
        let mut insert_dir = tx.prepare("INSERT INTO directories (path) VALUES (?1)")?;

        let mut insert_file = tx.prepare(
            "INSERT INTO files (path, parent_path, size, modified_at)
             VALUES (?1, ?2, ?3, ?4)",
        )?;

        while let Ok(message) = receiver.recv() {
            match message {
                WriteMessage::Directory { path, records } => {
                    let parent = path
                        .to_str()
                        .ok_or("Unsupported non-Unicode directory path")?;

                    insert_dir.execute(params![parent])?;

                    for record in records {
                        let modified = record
                            .modified_at
                            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                            .and_then(|duration| i64::try_from(duration.as_secs()).ok());

                        let file_path = record
                            .path
                            .to_str()
                            .ok_or("Unsupported non-Unicode file path")?;

                        insert_file.execute(params![
                            file_path,
                            parent,
                            i64::try_from(record.size)?,
                            modified
                        ])?;
                    }
                }

                WriteMessage::Finish => {
                    finished = true;
                    break;
                }
            }
        }
    }

    if !finished {
        return Err("Scan interrupted; index not committed".into());
    }

    tx.commit()?;

    Ok(())
}
