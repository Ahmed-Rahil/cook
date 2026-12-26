use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Literals
    Int(i64),
    Float(f64),
    Str(String),
    /// Part of an interpolated double-quoted string.
    InterpStart(String),
    InterpMid(String),
    InterpEnd(String),
    Ident(String),

    // Keywords
    Lowkey,    // let
    Deadass,   // const
    Nocap,     // true
    Cap,       // false
    Ghost,     // null
    Cook,      // fn
    Yeet,      // return
    Fr,        // if
    Nah,       // else
    Clock,     // match
    Era,       // case
    Whatever,  // default
    Spin,      // for
    In,        // in
    Grind,     // while
    Dip,       // break
    Skip,      // continue
    Risk,      // try
    Flop,      // catch
    Periodt,   // finally
    Crashout,  // throw
    Blueprint, // class
    Me,        // self / this
    Yoink,     // import
    From,      // from
    As,        // as
    Drop,      // export
    Chill,     // async
    Holup,     // await
    Aint,      // !
    And,       // &&
    Or,        // ||
    Is,        // ==
    Isnt,      // !=

    // Delimiters
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Semicolon,
    Dot,
    DotDot,
    DotDotEq,
    DotDotDot,
    Question,
    QuestionDot,
    QuestionQuestion,
    FatArrow,  // =>
    ThinArrow, // ->
    Pipe,      // |
    PipeGt,    // |>

    // Operators
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AmpAmp,
    PipePipe,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,

    // Structure
    Newline,
    Eof,
}

impl TokenKind {
    pub fn lookup_keyword(word: &str) -> Option<TokenKind> {
        match word {
            "lowkey" => Some(TokenKind::Lowkey),
            "deadass" => Some(TokenKind::Deadass),
            "nocap" => Some(TokenKind::Nocap),
            "cap" => Some(TokenKind::Cap),
            "ghost" => Some(TokenKind::Ghost),
            "cook" => Some(TokenKind::Cook),
            "yeet" => Some(TokenKind::Yeet),
            "fr" => Some(TokenKind::Fr),
            "nah" => Some(TokenKind::Nah),
            "clock" => Some(TokenKind::Clock),
            "era" => Some(TokenKind::Era),
            "whatever" => Some(TokenKind::Whatever),
            "spin" => Some(TokenKind::Spin),
            "in" => Some(TokenKind::In),
            "grind" => Some(TokenKind::Grind),
            "dip" => Some(TokenKind::Dip),
            "skip" => Some(TokenKind::Skip),
            "risk" => Some(TokenKind::Risk),
            "flop" => Some(TokenKind::Flop),
            "periodt" => Some(TokenKind::Periodt),
            "crashout" => Some(TokenKind::Crashout),
            "blueprint" => Some(TokenKind::Blueprint),
            "me" => Some(TokenKind::Me),
            "yoink" => Some(TokenKind::Yoink),
            "from" => Some(TokenKind::From),
            "as" => Some(TokenKind::As),
            "drop" => Some(TokenKind::Drop),
            "chill" => Some(TokenKind::Chill),
            "holup" => Some(TokenKind::Holup),
            "aint" => Some(TokenKind::Aint),
            "and" => Some(TokenKind::And),
            "or" => Some(TokenKind::Or),
            "is" => Some(TokenKind::Is),
            "isnt" => Some(TokenKind::Isnt),
            _ => None,
        }
    }

    pub fn human_name(&self) -> String {
        match self {
            TokenKind::Int(v) => format!("integer `{v}`"),
            TokenKind::Float(v) => format!("float `{v}`"),
            TokenKind::Str(_) => "string".to_string(),
            TokenKind::InterpStart(_) | TokenKind::InterpMid(_) | TokenKind::InterpEnd(_) => {
                "interpolated string".to_string()
            }
            TokenKind::Ident(s) => format!("identifier `{s}`"),
            TokenKind::Lowkey => "`lowkey`".to_string(),
            TokenKind::Deadass => "`deadass`".to_string(),
            TokenKind::Nocap => "`nocap`".to_string(),
            TokenKind::Cap => "`cap`".to_string(),
            TokenKind::Ghost => "`ghost`".to_string(),
            TokenKind::Cook => "`cook`".to_string(),
            TokenKind::Yeet => "`yeet`".to_string(),
            TokenKind::Fr => "`fr`".to_string(),
            TokenKind::Nah => "`nah`".to_string(),
            TokenKind::Clock => "`clock`".to_string(),
            TokenKind::Era => "`era`".to_string(),
            TokenKind::Whatever => "`whatever`".to_string(),
            TokenKind::Spin => "`spin`".to_string(),
            TokenKind::In => "`in`".to_string(),
            TokenKind::Grind => "`grind`".to_string(),
            TokenKind::Dip => "`dip`".to_string(),
            TokenKind::Skip => "`skip`".to_string(),
            TokenKind::Risk => "`risk`".to_string(),
            TokenKind::Flop => "`flop`".to_string(),
            TokenKind::Periodt => "`periodt`".to_string(),
            TokenKind::Crashout => "`crashout`".to_string(),
            TokenKind::Blueprint => "`blueprint`".to_string(),
            TokenKind::Me => "`me`".to_string(),
            TokenKind::Yoink => "`yoink`".to_string(),
            TokenKind::From => "`from`".to_string(),
            TokenKind::As => "`as`".to_string(),
            TokenKind::Drop => "`drop`".to_string(),
            TokenKind::Chill => "`chill`".to_string(),
            TokenKind::Holup => "`holup`".to_string(),
            TokenKind::Aint => "`aint`".to_string(),
            TokenKind::And => "`and`".to_string(),
            TokenKind::Or => "`or`".to_string(),
            TokenKind::Is => "`is`".to_string(),
            TokenKind::Isnt => "`isnt`".to_string(),
            TokenKind::LParen => "`(`".to_string(),
            TokenKind::RParen => "`)`".to_string(),
            TokenKind::LBrace => "`{`".to_string(),
            TokenKind::RBrace => "`}`".to_string(),
            TokenKind::LBracket => "`[`".to_string(),
            TokenKind::RBracket => "`]`".to_string(),
            TokenKind::Comma => "`,`".to_string(),
            TokenKind::Colon => "`:`".to_string(),
            TokenKind::Semicolon => "`;`".to_string(),
            TokenKind::Dot => "`.`".to_string(),
            TokenKind::DotDot => "`..`".to_string(),
            TokenKind::DotDotEq => "`..=`".to_string(),
            TokenKind::DotDotDot => "`...`".to_string(),
            TokenKind::Question => "`?`".to_string(),
            TokenKind::QuestionDot => "`?.`".to_string(),
            TokenKind::QuestionQuestion => "`??`".to_string(),
            TokenKind::FatArrow => "`=>`".to_string(),
            TokenKind::ThinArrow => "`->`".to_string(),
            TokenKind::Pipe => "`|`".to_string(),
            TokenKind::PipeGt => "`|>`".to_string(),
            TokenKind::Plus => "`+`".to_string(),
            TokenKind::Minus => "`-`".to_string(),
            TokenKind::Star => "`*`".to_string(),
            TokenKind::Slash => "`/`".to_string(),
            TokenKind::Percent => "`%`".to_string(),
            TokenKind::Eq => "`=`".to_string(),
            TokenKind::EqEq => "`==`".to_string(),
            TokenKind::Bang => "`!`".to_string(),
            TokenKind::BangEq => "`!=`".to_string(),
            TokenKind::Lt => "`<`".to_string(),
            TokenKind::LtEq => "`<=`".to_string(),
            TokenKind::Gt => "`>`".to_string(),
            TokenKind::GtEq => "`>=`".to_string(),
            TokenKind::AmpAmp => "`&&`".to_string(),
            TokenKind::PipePipe => "`||`".to_string(),
            TokenKind::PlusEq => "`+=`".to_string(),
            TokenKind::MinusEq => "`-=`".to_string(),
            TokenKind::StarEq => "`*=`".to_string(),
            TokenKind::SlashEq => "`/=`".to_string(),
            TokenKind::PercentEq => "`%=`".to_string(),
            TokenKind::Newline => "newline".to_string(),
            TokenKind::Eof => "end of file".to_string(),
        }
    }
}

pub const ALL_KEYWORDS: &[&str] = &[
    "lowkey", "deadass", "nocap", "cap", "ghost", "cook", "yeet", "fr", "nah", "clock", "era",
    "whatever", "spin", "in", "grind", "dip", "skip", "risk", "flop", "periodt", "crashout",
    "blueprint", "me", "yoink", "from", "as", "drop", "chill", "holup", "aint", "and", "or", "is",
    "isnt",
];

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}
