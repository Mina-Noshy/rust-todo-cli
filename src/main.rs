use bincode::{deserialize, serialize};
use serde::{Deserialize, Serialize};
use sled::Db;
use std::env;
use std::io;

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Task {
    id: u64,
    name: String,
    description: String,
    is_completed: bool,
}

const DATABASE_NAME: &str = "tasks_db";

#[derive(Debug)]
enum AppError {
    DatabaseError(sled::Error),
    SerializationError(bincode::Error),
    IoError(std::io::Error),
}

impl From<sled::Error> for AppError {
    fn from(err: sled::Error) -> Self {
        AppError::DatabaseError(err)
    }
}

impl From<bincode::Error> for AppError {
    fn from(err: bincode::Error) -> Self {
        AppError::SerializationError(err)
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::IoError(err)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::DatabaseError(e) => write!(f, "Database error: {}", e),
            AppError::SerializationError(e) => write!(f, "Serialization error: {}", e),
            AppError::IoError(e) => write!(f, "IO error: {}", e),
        }
    }
}

impl std::error::Error for AppError {}

struct TaskManager {
    db: Db,
    next_id: u64,
}

impl TaskManager {
    fn new() -> Result<Self, AppError> {
        let db = sled::open(DATABASE_NAME)?;
        let next_id = Self::get_next_id(&db);
        Ok(TaskManager { db, next_id })
    }

    fn get_next_id(db: &Db) -> u64 {
        let mut max_id = 0u64;
        for result in db.iter() {
            if let Ok((key, _)) = result {
                // Convert key bytes directly to u64
                if key.len() == 8 {
                    // u64 takes 8 bytes
                    let mut bytes = [0u8; 8];
                    if key.len() == 8 {
                        bytes.copy_from_slice(&key);
                        let id = u64::from_be_bytes(bytes);
                        if id > max_id {
                            max_id = id;
                        }
                    }
                }
            }
        }
        max_id + 1
    }

    fn add_task(&mut self, name: String, description: String) -> Result<(), AppError> {
        let task = Task {
            id: self.next_id,
            name,
            description,
            is_completed: false,
        };

        let key = self.next_id.to_be_bytes(); // Use raw u64 bytes as key
        let serialized = serialize(&task)?;
        self.db.insert(key, serialized)?;
        self.db.flush()?; // Ensure data is written to disk
        self.next_id += 1;

        println!("Task added: {} - {}", task.name, task.description);
        Ok(())
    }

    fn get_task(&self, id: u64) -> Result<Option<Task>, AppError> {
        let key = id.to_be_bytes();
        if let Some(value) = self.db.get(key)? {
            let task: Task = deserialize(&value)?;
            Ok(Some(task))
        } else {
            Ok(None)
        }
    }

    fn get_all_tasks(&self) -> Result<Vec<Task>, AppError> {
        let mut tasks = Vec::new();

        for entry in self.db.iter() {
            let (_, value) = entry?;
            let task: Task = deserialize(&value)?;
            tasks.push(task);
        }

        // Sort tasks by ID for consistent ordering
        tasks.sort_by_key(|task| task.id);
        Ok(tasks)
    }

    fn mark_task_completed(&self, id: u64) -> Result<bool, AppError> {
        if let Some(mut task) = self.get_task(id)? {
            task.is_completed = true;
            let key = id.to_be_bytes();
            let serialized = serialize(&task)?;
            self.db.insert(key, serialized)?;
            self.db.flush()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn remove_task(&self, id: u64) -> Result<bool, AppError> {
        let key = id.to_be_bytes();
        let result = self.db.remove(key)?;
        if result.is_some() {
            self.db.flush()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn clear_all_tasks(&mut self) -> Result<(), AppError> {
        // Use sled's clear method to remove all entries
        self.db.clear()?;
        self.db.flush()?;
        self.next_id = 1; // Reset to start from 1

        println!("All tasks cleared.");
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut task_manager = TaskManager::new()?;

    let args: Vec<String> = env::args().collect();

    match args.get(1).map(|s| s.as_str()) {
        Some("--add") | Some("-a") => {
            let mut name: Option<String> = None;
            let mut description: Option<String> = None;

            // Iterate over arguments in pairs (flag, value)
            let mut i = 2;
            while i < args.len() {
                match args.get(i).map(|s| s.as_str()) {
                    Some("--name") | Some("-n") => {
                        if let Some(value) = args.get(i + 1) {
                            name = Some(value.to_string());
                            i += 2;
                        } else {
                            println!("Missing value for --name/-n");
                            break;
                        }
                    }
                    Some("--description") | Some("-d") => {
                        if let Some(value) = args.get(i + 1) {
                            description = Some(value.to_string());
                            i += 2;
                        } else {
                            println!("Missing value for --description/-d");
                            break;
                        }
                    }
                    Some(flag) => {
                        println!("Unknown flag: {}", flag);
                        i += 1;
                    }
                    None => break,
                }
            }

            // Check if both name and description are provided
            match (name, description) {
                (Some(n), Some(d)) => {
                    task_manager.add_task(n, d)?;
                }
                (None, Some(_)) => println!("Please provide a name using --name or -n"),
                (Some(_), None) => {
                    println!("Please provide a description using --description or -d")
                }
                (None, None) => println!(
                    "Please provide both name (--name/-n) and description (--description/-d)"
                ),
            }
        }
        Some("--list") | Some("-l") => {
            let tasks = task_manager.get_all_tasks()?;
            if tasks.is_empty() {
                println!("No tasks found.");
            } else {
                println!("Tasks:");
                for task in tasks {
                    let status = if task.is_completed { "✓" } else { "○" };
                    println!(
                        "{} [{}] {} - {}",
                        status, task.id, task.name, task.description
                    );
                }
            }
        }
        Some("--complete") | Some("-c") => {
            let id_str = args.get(2).map(|s| s.to_string()).unwrap();
            if let Ok(id) = id_str.trim().parse::<u64>() {
                if task_manager.mark_task_completed(id)? {
                    println!("Task {} marked as completed.", id);
                } else {
                    println!("Task with ID {} not found.", id);
                }
            } else {
                println!("Invalid task ID format.");
            }
        }
        Some("--remove") | Some("-r") => {
            let id_str = args.get(2).map(|s| s.to_string()).unwrap();
            if let Ok(id) = id_str.trim().parse::<u64>() {
                if task_manager.remove_task(id)? {
                    println!("Task {} removed.", id);
                } else {
                    println!("Task with ID {} not found.", id);
                }
            } else {
                println!("Invalid task ID format.");
            }
        }
        Some("--clear") | Some("-x") => {
            let confirmation = get_input("Are you sure you want to clear all tasks? (y/N): ");
            if confirmation.to_lowercase() != "y" {
                println!("Clear operation cancelled.");
                return Ok(());
            }
            task_manager.clear_all_tasks()?;
        }
        Some("--help") | Some("-h") | None => {
            print_help();
        }
        _ => {
            println!("Unknown command. Use 'help' for available commands.");
            print_help();
        }
    }

    Ok(())
}

fn get_input(prompt: &str) -> String {
    eprint!("{}", prompt);

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .expect("Failed to read line");

    input.trim().to_string()
}

fn print_help() {
    println!(
        r#"Todo CLI App
Available commands:
  [--add, -a]          - Add a new task
  [--list, -l]         - List all tasks
  [--complete, -c]     - Mark a task as completed
  [--remove, -r]       - Remove a task
  [--clear, -x]        - Clear all tasks
  [--help, -h]         - Show this help message
  [--name, -n]         - Insert task name (for add)
  [--description, -d]  - Insert task description (for add)"#
    );
}
