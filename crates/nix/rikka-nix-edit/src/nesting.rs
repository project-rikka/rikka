use rnix::SyntaxKind::{self, *};

#[derive(Default)]
struct Scope {
    lasting: usize,
    until_separator: usize,
}

impl Scope {
    fn depth(&self) -> usize {
        1 + self.lasting + self.until_separator
    }
}

pub(crate) fn depth(source: &str) -> usize {
    let mut scopes = vec![Scope::default()];
    let mut outer = 0;
    let mut deepest = 0;
    for (kind, _) in rnix::tokenize(source) {
        if closes(kind) && scopes.len() > 1 {
            scopes.pop();
            outer -= scopes.last().map_or(0, Scope::depth);
            continue;
        }
        let Some(scope) = scopes.last_mut() else {
            break;
        };
        match kind {
            TOKEN_L_BRACE | TOKEN_L_BRACK | TOKEN_L_PAREN | TOKEN_INTERPOL_START => {
                outer += scope.depth();
                scopes.push(Scope::default());
            }
            TOKEN_SEMICOLON | TOKEN_COMMA => scope.until_separator = 0,
            TOKEN_WITH | TOKEN_ASSERT | TOKEN_LET => scope.lasting += 1,
            kind if nests(kind) => scope.until_separator += 1,
            _ => {}
        }
        deepest = deepest.max(outer + scopes.last().map_or(0, Scope::depth));
    }
    deepest
}

fn closes(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        TOKEN_R_BRACE | TOKEN_R_BRACK | TOKEN_R_PAREN | TOKEN_INTERPOL_END
    )
}

fn nests(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        TOKEN_ADD
            | TOKEN_AND_AND
            | TOKEN_COLON
            | TOKEN_CONCAT
            | TOKEN_DIV
            | TOKEN_EQUAL
            | TOKEN_IF
            | TOKEN_IMPLICATION
            | TOKEN_INVERT
            | TOKEN_LESS
            | TOKEN_LESS_OR_EQ
            | TOKEN_MORE
            | TOKEN_MORE_OR_EQ
            | TOKEN_MUL
            | TOKEN_NOT_EQUAL
            | TOKEN_OR_OR
            | TOKEN_PIPE_LEFT
            | TOKEN_PIPE_RIGHT
            | TOKEN_QUESTION
            | TOKEN_SUB
            | TOKEN_UPDATE
    )
}
