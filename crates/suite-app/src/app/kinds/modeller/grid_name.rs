#[derive(Debug, Clone)]
pub struct GridName {
    pub index: usize,
    pub end: usize,
    pub original: String,
    pub value: String,
    pub invalid: bool,
}
