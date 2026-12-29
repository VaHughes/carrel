// The argument lists of Carrel's own formula parser, from which the Rust
// reader decided how much each control word reads. gen_tables.py reads them.

const NO_ARGUMENT: &[&str] = &[
    "Alpha", "And", "Angstrom", "Bbbk", "Beta", "Bot", "Box", "Bumpeq", "Cap", "Chi",
    "Colonapprox", "Coloneq", "Coloneqq", "Colonsim", "Cup", "Dash", "Delta", "Diamond",
    "Doteq", "Downarrow", "Earth", "Epsilon", "Eqcolon", "Eqqcolon", "Eta", "Finv", "Game",
    "Gamma", "Im", "Iota", "Join", "Kappa", "Lambda", "Leftarrow", "Leftrightarrow",
    "Lleftarrow", "Longleftarrow", "Longleftrightarrow", "Longrightarrow", "Lsh", "Mu", "Nu",
    "Omega", "Omicron", "Otimes", "P", "Perp", "Phi", "Pi", "Pr", "Psi", "QED", "Re", "Rho",
    "Rightarrow", "Rrightarrow", "Rsh", "S", "Sigma", "Subset", "Supset", "Tau", "Theta",
    "Uparrow", "Updownarrow", "Upsilon", "Vdash", "Vert", "Vvdash", "Xi", "Zeta", "aleph",
    "alpha", "amalg", "angle", "approx", "approxcolon", "approxcoloncolon", "approxeq",
    "arccos", "arceq", "arcsin", "arctan", "arg", "ast", "astrosun", "asymp", "backcong",
    "backdprime", "backepsilon", "backprime", "backsim", "backsimeq", "backslash",
    "backtrprime", "ballotx", "barwedge", "because", "beta", "beth", "between", "bf", "bigcap",
    "bigcirc", "bigcup", "bigodot", "bigoplus", "bigotimes", "bigsqcap", "bigsqcup", "bigstar",
    "bigtimes", "bigtriangledown", "bigtriangleup", "biguplus", "bigvee", "bigwedge",
    "blackhourglass", "blacklozenge", "blacksquare", "blacktriangle", "blacktriangledown",
    "blacktriangleleft", "blacktriangleright", "bmod", "bot", "bowtie", "boxast", "boxbox",
    "boxcircle", "boxdot", "boxminus", "boxplus", "boxtimes", "bullet", "bumpeq", "cal", "cap",
    "cdot", "cdotp", "cdots", "cent", "centerdot", "checkmark", "chi", "circ", "circeq",
    "circlearrowleft", "circlearrowright", "circledR", "circledS", "circledast", "circledcirc",
    "circleddash", "circledequal", "circledparallel", "circledvert", "circlehbar", "clubsuit",
    "coh", "colon", "colonapprox", "coloncolon", "coloncolonapprox", "coloncolonequals",
    "coloncolonminus", "coloncolonsim", "coloneq", "coloneqq", "colonequals", "colonminus",
    "colonsim", "complement", "concavediamond", "concavediamondtickleft",
    "concavediamondtickright", "cong", "coprod", "copyright", "cos", "cosh", "cot", "coth",
    "csc", "cup", "curlyeqprec", "curlyeqsucc", "curlyvee", "curlywedge", "curvearrowleft",
    "curvearrowright", "dag", "dagger", "daleth", "dashleftarrow", "dashrightarrow", "dashv",
    "dblcolon", "ddag", "ddagger", "ddots", "deg", "degree", "delta", "det", "diagdown",
    "diagup", "diameter", "diamond", "diamondsuit", "digamma", "dim", "displaystyle", "div",
    "divideontimes", "doteq", "doteqdot", "dotplus", "dots", "dotsb", "dotsc", "dotsi", "dotsm",
    "dotso", "doublebarwedge", "doublecap", "downarrow", "downdownarrows", "downharpoonleft",
    "downharpoonright", "dprime", "ell", "emptyset", "enspace", "epsilon", "eqcirc", "eqcolon",
    "eqdef", "eqeq", "eqqcolon", "eqsim", "eqslantgtr", "eqslantless", "equiv", "eta", "eth",
    "euro", "exists", "exp", "fallingdotseq", "female", "fint", "flat", "forall", "frown",
    "fullouterjoin", "gamma", "gcd", "ge", "geq", "geqq", "geqslant", "gets", "gg", "ggg",
    "gggtr", "gimel", "gnapprox", "gneq", "gneqq", "gnsim", "gt", "gtrapprox", "gtrdot",
    "gtreqless", "gtreqqless", "gtrless", "gtrsim", "gvertneqq", "hbar", "heartsuit", "hom",
    "hookleftarrow", "hookrightarrow", "hourglass", "hslash", "iddots", "idotsin", "iff",
    "iiiint", "iiint", "iint", "imageof", "imath", "impliedby", "implies", "in", "inf", "infty",
    "int", "intBar", "intbar", "intcap", "intclockwise", "intcup", "intercal", "intlarhk",
    "intop", "intx", "iota", "isin", "it", "jmath", "kappa", "ker", "lAngle", "lBrace",
    "lBrack", "lVert", "lambda", "land", "langle", "lbrace", "lbrack", "lceil", "ldotp",
    "ldots", "le", "leadsto", "leftarrow", "leftarrowtail", "leftharpoondown", "leftharpoonup",
    "leftleftarrows", "leftmodels", "leftmoon", "leftouterjoin", "leftrightarrow",
    "leftrightarrows", "leftrightharpoons", "leftrightsquigarrow", "leftthreetimes", "leq",
    "leqq", "leqslant", "lessapprox", "lessdot", "lesseqgtr", "lesseqqgtr", "lessgtr",
    "lesssim", "lfloor", "lg", "lgroup", "lhd", "lightning", "lim", "liminf", "limsup", "ll",
    "llangle", "llcorner", "lll", "llless", "llparenthesis", "lmoustache", "ln", "lnapprox",
    "lneq", "lneqq", "lnot", "lnsim", "log", "longleftarrow", "longleftrightarrow",
    "longmapsto", "longrightarrow", "looparrowleft", "looparrowright", "lor", "lozenge",
    "lozengeminus", "lparen", "lq", "lrcorner", "lt", "ltimes", "lvert", "lvertneqq", "male",
    "maltese", "mapsfrom", "mapsto", "mathellipsis", "mathsterling", "mathstrut", "max",
    "measeq", "measuredangle", "medspace", "mho", "mid", "min", "minuscolon", "minuscoloncolon",
    "models", "mp", "mu", "multimap", "multimapboth", "multimapinv", "nLeftarrow",
    "nLeftrightarrow", "nRightarrow", "nVDash", "nVdash", "nabla", "natural", "ncong", "ne",
    "nearrow", "neg", "negmedspace", "negthickspace", "negthinspace", "neq", "nexists", "ngeq",
    "ngeqq", "ngeqslant", "ngtr", "ni", "nleftarrow", "nleftrightarrow", "nleq", "nleqq",
    "nleqslant", "nless", "nmid", "nobreakspace", "notin", "notni", "nparallel", "nprec",
    "npreceq", "nrightarrow", "nshortmid", "nshortparallel", "nsim", "nsubset", "nsubseteq",
    "nsubseteqq", "nsucc", "nsucceq", "nsupset", "nsupseteq", "nsupseteqq", "ntriangleleft",
    "ntrianglelefteq", "ntriangleright", "ntrianglerighteq", "nu", "nvDash", "nvdash",
    "nwarrow", "obar", "obslash", "odiv", "odot", "ogreaterthan", "oiiint", "oiint", "oint",
    "olessthan", "omega", "omicron", "ominus", "operp", "oplus", "origof", "oslash", "otimes",
    "otimeshat", "owns", "parallel", "parr", "partial", "permil", "perp", "phi", "pi",
    "pitchfork", "pm", "pointint", "pounds", "prec", "precapprox", "preccurlyeq", "preceq",
    "precnapprox", "precneqq", "precnsim", "precsim", "prime", "prod", "propto", "psi",
    "qprime", "qquad", "quad", "questeq", "rAngle", "rBrace", "rBrack", "rVert", "rangle",
    "ratio", "rbrace", "rbrack", "rceil", "restriction", "rfloor", "rgroup", "rhd", "rho",
    "rightarrow", "rightarrowtail", "rightharpoondown", "rightharpoonup", "rightleftarrows",
    "rightleftharpoons", "rightmoon", "rightouterjoin", "rightrightarrows", "rightsquigarrow",
    "rightthreetimes", "risingdotseq", "rm", "rmoustache", "rparen", "rppolint", "rq",
    "rrangle", "rrparenthesis", "rtimes", "rvert", "scoh", "scpolint", "scriptscriptstyle",
    "scriptstyle", "searrow", "sec", "setminus", "sf", "sgn", "sharp", "shortmid",
    "shortparallel", "sigma", "sim", "simeq", "sin", "sincoh", "sinh", "smallfrown", "smallint",
    "smallsetminus", "smallsmile", "smile", "smiley", "spadesuit", "sphericalangle", "sqcap",
    "sqcup", "sqint", "sqsubset", "sqsubseteq", "sqsupset", "sqsupseteq", "square", "sslash",
    "standardstate", "star", "stareq", "strictfi", "strictif", "strut", "subset", "subseteq",
    "subseteqq", "subsetneq", "subsetneqq", "succ", "succapprox", "succcurlyeq", "succeq",
    "succnapprox", "succneqq", "succnsim", "succsim", "sum", "sun", "sup", "supset", "supseteq",
    "supseteqq", "supsetneq", "supsetneqq", "surd", "swarrow", "tan", "tanh", "tau",
    "textstyle", "therefore", "theta", "thickapprox", "thicksim", "thickspace", "thinspace",
    "times", "to", "top", "triangle", "triangledown", "triangleleft", "trianglelefteq",
    "triangleminus", "triangleplus", "triangleq", "triangleright", "trianglerighteq",
    "triangletimes", "trprime", "tt", "twoheadleftarrow", "twoheadrightarrow", "ulcorner",
    "unlhd", "unrhd", "uparrow", "updownarrow", "upharpoonleft", "upharpoonright", "uplus",
    "upsilon", "upuparrows", "urcorner", "vDash", "varDelta", "varGamma", "varLambda",
    "varOmega", "varPhi", "varPi", "varPsi", "varSigma", "varTheta", "varUpsilon", "varXi",
    "varclubsuit", "vardiamondsuit", "varepsilon", "varheartsuit", "varkappa", "varnothing",
    "varointclockwise", "varphi", "varpi", "varpropto", "varrho", "varsigma", "varspadesuit",
    "varsubsetneq", "varsubsetneqq", "varsupsetneq", "varsupsetneqq", "vartheta", "vartriangle",
    "vartriangleleft", "vartriangleright", "vcentcolon", "vdash", "vdots", "vee", "veebar",
    "veeeq", "vert", "wedge", "wedgeq", "whitesquaretickleft", "whitesquaretickright", "with",
    "wp", "wr", "xi", "yen", "zeta",
];
const ONE_ARGUMENT: &[&str] = &[
    "Overrightarrow", "acute", "bar", "boldsymbol", "breve", "cancel", "check", "color", "ddot",
    "dot", "grave", "hat", "mathbb", "mathbbit", "mathbf", "mathbfcal", "mathbffrak",
    "mathbfit", "mathbfsfit", "mathbfsfup", "mathbfup", "mathbin", "mathcal", "mathclose",
    "mathfrak", "mathinner", "mathit", "mathnormal", "mathop", "mathopen", "mathord",
    "mathpunct", "mathrel", "mathring", "mathrm", "mathsf", "mathsfit", "mathsfup", "mathtt",
    "mathup", "not", "operatorname", "overbrace", "overbracket", "overgroup", "overleftarrow",
    "overleftharpoon", "overleftrightarrow", "overline", "overparen", "overrightarrow",
    "overrightharpoon", "pmod", "substack", "symbb", "symbbit", "symbf", "symbfcal",
    "symbffrak", "symbfit", "symbfsfit", "symbfsfup", "symbfup", "symcal", "symfrak", "symit",
    "symnormal", "symrm", "symsf", "symsfit", "symsfup", "symtt", "symup", "text", "textbf",
    "textit", "textrm", "textsf", "texttt", "tilde", "underbar", "underbrace", "underbracket",
    "undergroup", "underleftarrow", "underleftrightarrow", "underline", "underparen",
    "underrightarrow", "vec", "widecheck", "widehat", "wideparen", "widetilde",
];
const TWO_ARGUMENTS: &[&str] = &[
    "binom", "cfrac", "colorbox", "dbinom", "dfrac", "frac", "overset", "stackrel", "tbinom",
    "textcolor", "tfrac", "underset",
];
const THREE_ARGUMENTS: &[&str] = &["fcolorbox"];

/// How many arguments a control word reads and nothing else, for the ones
/// the scan can count; `None` is a command it cannot.
fn arity(word: &[u8]) -> Option<u8> {
    let word = std::str::from_utf8(word).ok()?;
    [NO_ARGUMENT, ONE_ARGUMENT, TWO_ARGUMENTS, THREE_ARGUMENTS]
        .iter()
        .position(|words| words.binary_search(&word).is_ok())
        .map(|wants| wants as u8)
}

/// What the scan found: see [`scan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Nesting {
    /// The deepest a group sits inside others.
    groups: u32,
    /// The most commands waiting on an argument at one point.
    bare: u32,
    /// The longest run of comments with no token between them.
    comments: u32,
    /// The formula defines a macro, or the scan gave up on its size.
    unbounded: bool,
}

impl Nesting {
    fn refused(&self) -> bool {
        self.unbounded
            || self.groups > MAX_DEPTH
            || self.bare > MAX_BARE_CHAIN
            || self.comments > MAX_COMMENT_RUN
    }
}

/// What cutting groups has cost so far, and the deepest nesting seen in it.
#[derive(Default)]
struct Cost {
    spent: usize,
    groups: u32,
}

/// The parser's own search for where a group ends, on `b` from just past the
/// opener: the length of the content, or `None` where the parser reports the
/// group unbalanced. It counts `open` and `close` wherever they stand —
/// `\left` inside braces, `\right` as the start of `\rightarrow` — skips
/// comments, and lets a backslash escape the byte after it. The scan has to
/// cut where the parser cuts, so this copies its loop rather than tidying it.
///
/// `cost` takes the bytes read, and how deep the group — itself `at` deep —
/// holds others of its kind: enough of those is a refusal already, without
/// cutting each in turn.
fn group_content(b: &[u8], open: &[u8], close: &[u8], at: u32, cost: &mut Cost) -> Option<usize> {
    let (mut escaped, mut index, mut depth) = (false, 0usize, 0u32);
    let balanced = loop {
        let closes = !escaped && b[index..].starts_with(close);
        if closes && depth == 0 {
            break true;
        }
        if index + close.len() > b.len() {
            break false;
        }
        if !escaped && b[index..].starts_with(open) {
            depth += 1;
            cost.groups = cost.groups.max(at.saturating_add(depth));
            index += open.len();
            continue;
        }
        if closes {
            depth -= 1;
            index += close.len();
            continue;
        }
        match b[index] {
            b'\\' => escaped = !escaped,
            b'%' if !escaped => match b[index..].iter().position(|&c| c == b'\n') {
                Some(line) => index += line,
                None => break false,
            },
            _ => escaped = false,
        }
        index += 1;
    };
    cost.spent += index;
    balanced.then_some(index)
}

/// The byte length of the character at `i`, which is in bounds.
fn char_len(b: &[u8], i: usize) -> usize {
    let len = match b[i] {
        0..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    };
    len.min(b.len() - i)
}

/// Past the whitespace at `i` — every kind `char::is_whitespace` knows, since
/// that is what the lexer trims — stopping at `end`.
fn skip_space(s: &str, mut i: usize, end: usize) -> usize {
    while i < end {
        let Some(c) = s[i..end].chars().next().filter(|c| c.is_whitespace()) else {
            break;
        };
        i += c.len_utf8();
    }
    i
}

/// Past whitespace and comments at `i`: where the lexer's next token starts.
/// `run` keeps the most comments skipped in one go.
fn skip_blank(s: &str, mut i: usize, end: usize, run: &mut u32) -> usize {
    let b = s.as_bytes();
    let mut comments = 0;
    loop {
        i = skip_space(s, i, end);
        if i >= end || b[i] != b'%' {
            break;
        }
        comments += 1;
        i = b[i..end]
            .iter()
            .position(|&c| c == b'\n')
            .map_or(end, |line| i + line + 1);
    }
    *run = (*run).max(comments);
    i
}

/// The control sequence whose name starts at `i`, just past the backslash:
/// its name — letters, or else one character — and where the lexer stands
/// after trimming the space behind it.
fn control_sequence(s: &str, i: usize, end: usize) -> (&[u8], usize) {
    let b = &s.as_bytes()[..end];
