use rikka_slang::{Compiler, Optimization};

#[derive(Debug)]
pub struct Compilers {
    pub optimized: Compiler,
    pub draft: Compiler,
}

impl Compilers {
    pub fn new(modules: &[(String, String)]) -> Result<Self, rikka_slang::Error> {
        let compiler = |optimization| {
            modules
                .iter()
                .fold(
                    Compiler::builder().optimization(optimization),
                    |builder, (name, text)| builder.module(name, text.clone()),
                )
                .build()
        };
        Ok(Self {
            optimized: compiler(Optimization::High)?,
            draft: compiler(Optimization::None)?,
        })
    }
}
