#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Bytes(usize, usize),
    Line(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub span: Span,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ok(Vec<(String, String)>),
    NotChecked(String),
    Problems(Vec<Problem>),
}
