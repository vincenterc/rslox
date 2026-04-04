use std::io::{self, Write};
use std::process;
use std::{env, fs};

mod chunk;
mod compiler;
mod debug;
mod object;
mod scanner;
mod table;
mod value;
mod vm;

use crate::vm::{InterpretResult, VM};

fn repl(mut vm: VM) {
    let mut line = String::new();

    loop {
        print!("> ");
        io::stdout().flush().expect("Could not flush stdout.");

        line.clear();
        match io::stdin().read_line(&mut line) {
            Ok(0) => {
                println!();
                break;
            }
            Ok(_) => {
                vm.interpret(&line);
            }
            Err(error) => {
                eprintln!("Could not read input: {}", error);
            }
        }
    }
}

fn run_file(path: &str, mut vm: VM) {
    let source = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            match err.kind() {
                io::ErrorKind::NotFound => {
                    eprintln!("Could not find file \"{path}\".");
                }
                io::ErrorKind::PermissionDenied => {
                    eprintln!("Permission denied to read file \"{path}\".")
                }
                _ => {
                    eprintln!("Could not read file \"{path}\".");
                }
            }
            process::exit(74);
        }
    };
    let result = vm.interpret(&source);

    match result {
        InterpretResult::CompileError => process::exit(65),
        InterpretResult::RuntimeError => process::exit(70),
        InterpretResult::Ok => {}
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    let mut vm = VM::new();
    vm.init_string = Some(vm.copy_string("init"));

    match args.len() {
        1 => repl(vm),
        2 => run_file(&args[1], vm),
        _ => {
            println!("Usage: rslox [path]");
            process::exit(64);
        }
    }
}
