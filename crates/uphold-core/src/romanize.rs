use pinyin::ToPinyin;

pub fn is_non_latin_script(c: char) -> bool {
    let cp = c as u32;
    (0x3040..=0x30FF).contains(&cp)
        || (0x31F0..=0x31FF).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0x4E00..=0x9FFF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0x1100..=0x11FF).contains(&cp)
        || (0x3130..=0x318F).contains(&cp)
        || (0x0400..=0x04FF).contains(&cp)
        || (0x0370..=0x03FF).contains(&cp)
        || (0x0600..=0x06FF).contains(&cp)
        || (0x0E00..=0x0E7F).contains(&cp)
}

pub fn has_kana(text: &str) -> bool {
    text.chars().any(|c| {
        let cp = c as u32;
        (0x3040..=0x309F).contains(&cp) || (0x30A0..=0x30FF).contains(&cp)
    })
}

pub fn has_non_latin(text: &str) -> bool {
    let mut script_chars = 0usize;
    let mut total_alpha = 0usize;
    for c in text.chars() {
        if is_non_latin_script(c) {
            script_chars += 1;
            total_alpha += 1;
        } else if c.is_alphabetic() {
            total_alpha += 1;
        }
    }
    script_chars > 0 && (script_chars * 5 >= total_alpha.max(1))
}

fn kata_to_hira(c: char) -> char {
    let cp = c as u32;
    if (0x30A1..=0x30F6).contains(&cp) {
        char::from_u32(cp - 0x60).unwrap_or(c)
    } else {
        c
    }
}

fn kana_digraph(a: char, b: char) -> Option<&'static str> {
    match (a, b) {
        ('き', 'ゃ') => Some("kya"), ('き', 'ゅ') => Some("kyu"), ('き', 'ょ') => Some("kyo"),
        ('し', 'ゃ') => Some("sha"), ('し', 'ゅ') => Some("shu"), ('し', 'ょ') => Some("sho"),
        ('ち', 'ゃ') => Some("cha"), ('ち', 'ゅ') => Some("chu"), ('ち', 'ょ') => Some("cho"),
        ('に', 'ゃ') => Some("nya"), ('に', 'ゅ') => Some("nyu"), ('に', 'ょ') => Some("nyo"),
        ('ひ', 'ゃ') => Some("hya"), ('ひ', 'ゅ') => Some("hyu"), ('ひ', 'ょ') => Some("hyo"),
        ('み', 'ゃ') => Some("mya"), ('み', 'ゅ') => Some("myu"), ('み', 'ょ') => Some("myo"),
        ('り', 'ゃ') => Some("rya"), ('り', 'ゅ') => Some("ryu"), ('り', 'ょ') => Some("ryo"),
        ('ぎ', 'ゃ') => Some("gya"), ('ぎ', 'ゅ') => Some("gyu"), ('ぎ', 'ょ') => Some("gyo"),
        ('じ', 'ゃ') => Some("ja"),  ('じ', 'ゅ') => Some("ju"),  ('じ', 'ょ') => Some("jo"),
        ('び', 'ゃ') => Some("bya"), ('び', 'ゅ') => Some("byu"), ('び', 'ょ') => Some("byo"),
        ('ぴ', 'ゃ') => Some("pya"), ('ぴ', 'ゅ') => Some("pyu"), ('ぴ', 'ょ') => Some("pyo"),
        ('ふ', 'ぁ') => Some("fa"),  ('ふ', 'ぃ') => Some("fi"),  ('ふ', 'ぇ') => Some("fe"), ('ふ', 'ぉ') => Some("fo"),
        ('て', 'ぃ') => Some("ti"),  ('で', 'ぃ') => Some("di"),  ('ヴ', 'ぁ') => Some("va"),
        ('し', 'ぇ') => Some("she"), ('ち', 'ぇ') => Some("che"), ('じ', 'ぇ') => Some("je"),
        _ => None,
    }
}

fn kana_single(c: char) -> Option<&'static str> {
    match c {
        'あ' | 'ぁ' => Some("a"),  'い' | 'ぃ' => Some("i"),  'う' | 'ぅ' => Some("u"),
        'え' | 'ぇ' => Some("e"),  'お' | 'ぉ' => Some("o"),
        'か' => Some("ka"), 'き' => Some("ki"), 'く' => Some("ku"), 'け' => Some("ke"), 'こ' => Some("ko"),
        'さ' => Some("sa"), 'し' => Some("shi"),'す' => Some("su"), 'せ' => Some("se"), 'そ' => Some("so"),
        'た' => Some("ta"), 'ち' => Some("chi"),'つ' => Some("tsu"),'て' => Some("te"), 'と' => Some("to"),
        'な' => Some("na"), 'に' => Some("ni"), 'ぬ' => Some("nu"), 'ね' => Some("ne"), 'の' => Some("no"),
        'は' => Some("ha"), 'ひ' => Some("hi"), 'ふ' => Some("fu"), 'へ' => Some("he"), 'ほ' => Some("ho"),
        'ま' => Some("ma"), 'み' => Some("mi"), 'む' => Some("mu"), 'め' => Some("me"), 'も' => Some("mo"),
        'や' | 'ゃ' => Some("ya"), 'ゆ' | 'ゅ' => Some("yu"), 'よ' | 'ょ' => Some("yo"),
        'ら' => Some("ra"), 'り' => Some("ri"), 'る' => Some("ru"), 'れ' => Some("re"), 'ろ' => Some("ro"),
        'わ' | 'ゎ' => Some("wa"), 'ゐ' => Some("wi"), 'ゑ' => Some("we"), 'を' => Some("wo"), 'ん' => Some("n"),
        'が' => Some("ga"), 'ぎ' => Some("gi"), 'ぐ' => Some("gu"), 'げ' => Some("ge"), 'ご' => Some("go"),
        'ざ' => Some("za"), 'じ' => Some("ji"), 'ず' => Some("zu"), 'ぜ' => Some("ze"), 'ぞ' => Some("zo"),
        'だ' => Some("da"), 'ぢ' => Some("ji"), 'づ' => Some("zu"), 'デ' | 'で' => Some("de"), 'ど' => Some("do"),
        'ば' => Some("ba"), 'び' => Some("bi"), 'ぶ' => Some("bu"), 'べ' => Some("be"), 'ぼ' => Some("bo"),
        'ぱ' => Some("pa"), 'ぴ' => Some("pi"), 'ぷ' => Some("pu"), 'ぺ' => Some("pe"), 'ぽ' => Some("po"),
        'ゔ' | 'ヴ' => Some("vu"),
        '。' => Some("."), '、' => Some(", "), '「' | '」' | '『' | '』' => Some("\""),
        '・' => Some(" "), '　' => Some(" "),
        _ => None,
    }
}

fn match_ja_compound(slice: &[char]) -> Option<(usize, &'static str)> {
    const COMPOUNDS: &[(&str, &str)] = &[
        // Multi-char verbs, idioms, nouns & common song phrases (longest-first within tie groups)
        ("認めていた", "mitomete ita"),
        ("認めて", "mitomete"),
        ("認める", "mitomeru"),
        ("現れない", "arawarenai"),
        ("現れた", "arawareta"),
        ("現れる", "arawareru"),
        ("生まれ変わり", "umarekawari"),
        ("ありがとう", "arigatou"),
        ("さようなら", "sayounara"),
        ("さよなら", "sayonara"),
        ("ひとりぼっち", "hitoribocchi"),
        ("いつまでも", "itsumademo"),
        ("どこまでも", "dokomademo"),
        ("それでも", "soredemo"),
        ("ありがとう", "arigatou"),
        ("大丈夫", "daijoubu"),
        ("一番星", "ichibanboshi"),
        ("金輪際", "konrinzai"),
        ("愛してる", "aishiteru"),
        ("愛して", "aishite"),
        ("忘れない", "wasurenai"),
        ("忘れて", "wasurete"),
        ("忘れる", "wasureru"),
        ("離さない", "hanasanai"),
        ("離れて", "hanarete"),
        ("抱きしめて", "dakishimete"),
        ("抱きしめ", "dakishime"),
        ("信じてる", "shinjiteru"),
        ("信じて", "shinjite"),
        ("探して", "sagashite"),
        ("見つけて", "mitsukete"),
        ("見つめて", "mitsumete"),
        ("聞こえる", "kikoeru"),
        ("届かない", "todokanai"),
        ("届く", "todoku"),
        ("止まらない", "tomaranai"),
        ("終わらない", "owaranai"),
        ("始まる", "hajimaru"),
        ("始まり", "hajimari"),
        ("終わり", "owari"),
        ("変わる", "kawaru"),
        ("変わら", "kawara"),
        ("迷わない", "mayowanai"),
        ("泣かないで", "nakanaide"),
        ("笑って", "waratte"),
        ("消えない", "kienai"),
        ("消えて", "kiete"),
        ("消える", "kieru"),
        ("落ちる", "ochiru"),
        ("落ちて", "ochite"),
        ("走る", "hashiru"),
        ("歩いて", "aruite"),
        ("歩く", "aruku"),
        ("輝く", "kagayaku"),
        ("光る", "hikaru"),
        ("夢の中", "yume no naka"),
        ("心の中", "kokoro no naka"),
        ("瞳の奥", "hitomi no oku"),
        ("手のひら", "tenohira"),
        ("真夜中", "mayonaka"),
        ("何度でも", "nando demo"),
        ("臆病な", "okubyou na"),
        ("臆病", "okubyou"),
        ("過去", "kako"),
        ("未来", "mirai"),
        ("現在", "genzai"),
        ("記憶", "kioku"),
        ("約束", "yakusoku"),
        ("孤独", "kodoku"),
        ("笑顔", "egao"),
        ("痛み", "itami"),
        ("傷跡", "kizuato"),
        ("運命", "unmei"),
        ("奇跡", "kiseki"),
        ("言葉", "kotoba"),
        ("魔法", "mahou"),
        ("夢中", "muchuu"),
        ("本当", "hontou"),
        ("一緒", "issho"),
        ("絶対", "zettai"),
        ("全部", "zenbu"),
        ("自分", "jibun"),
        ("時間", "jikan"),
        ("気持ち", "kimochi"),
        ("理由", "riyuu"),
        ("意味", "imi"),
        ("秘密", "himitsu"),
        ("夜空", "yozora"),
        ("青空", "aozora"),
        ("星空", "hoshizora"),
        ("太陽", "taiyou"),
        ("季節", "kisetsu"),
        ("青春", "seishun"),
        ("感情", "kanjou"),
        ("瞬間", "shunkan"),
        ("永遠", "eien"),
        ("世界", "sekai"),
        ("宇宙", "uchuu"),
        ("後悔", "koukai"),
        ("希望", "kibou"),
        ("存在", "sonzai"),
        ("呼吸", "kokyuu"),
        ("鼓動", "kodou"),
        ("心臓", "shinzou"),
        ("物語", "monogatari"),
        ("現実", "genjitsu"),
        ("幻想", "gensou"),
        ("悪夢", "akumu"),
        ("自由", "jiyuu"),
        ("正義", "seigi"),
        ("大好き", "daisuki"),
        ("好き", "suki"),
        ("嫌い", "kirai"),
        ("寂しい", "sabishii"),
        ("悲しい", "kanashii"),
        ("嬉しい", "ureshii"),
        ("苦しい", "kurushii"),
        ("優しい", "yasashii"),
        ("眩しい", "mabushii"),
        ("儚い", "hakanai"),
        ("強い", "tsuyoi"),
        ("弱い", "yowai"),
        ("遠い", "tooi"),
        ("近い", "chikai"),
        ("深い", "fukai"),
        ("高い", "takai"),
        ("新しい", "atarashii"),
        ("懐かしい", "natsukashii"),
        ("美しい", "utsukushii"),
        ("最初", "saisho"),
        ("最後", "saigo"),
        ("何度", "nando"),
        ("誰か", "dareka"),
        ("誰も", "daremo"),
        ("何も", "nanimo"),
        ("何か", "nanika"),
        ("全て", "subete"),
        ("場所", "basho"),
        ("景色", "keshiki"),
        ("朝日", "asahi"),
        ("夕焼け", "yuuyake"),
        ("今日", "kyou"),
        ("昨日", "kinou"),
        ("明日", "ashita"),
        ("一人", "hitori"),
        ("二人", "futari"),
        ("背中", "senaka"),
        ("足音", "ashioto"),
        ("指先", "yubisaki"),
        ("唇", "kuchibiru"),
        ("花火", "hanabi"),
        ("桜", "sakura"),
        ("願い", "negai"),
        ("祈り", "inori"),
        ("誓い", "chikai"),
        ("瞳", "hitomi"),
        ("世界", "sekai"),
        ("地球", "chikyuu"),
        ("星座", "seiza"),
        ("銀河", "ginga"),
        ("流星", "ryuusei"),
        ("天使", "tenshi"),
        ("悪魔", "akuma"),
        ("運命", "unmei"),
        ("名前", "namae"),
        ("部屋", "heya"),
        ("笑顔", "egao"),
        ("思い出", "omoide"),
        ("思い", "omoi"),
        ("思う", "omou"),
        ("言葉", "kotoba"),
        ("人生", "jinsei"),
        ("人間", "ningen"),
        ("今日", "kyou"),
        ("今夜", "konya"),
        ("毎日", "mainichi"),
        ("大人", "otona"),
        ("子供", "kodomo"),
        ("友達", "tomodachi"),
        ("恋人", "koibito"),
        ("彼女", "kanojo"),
        ("彼氏", "kareshi"),
        ("あなた", "anata"),
        ("貴方", "anata"),
        ("僕ら", "bokura"),
        ("僕達", "bokutachi"),
        ("私達", "watashitachi"),
        ("俺達", "oretachi"),
        ("君ら", "kimira"),
        ("君達", "kimitachi"),
        ("ごめん", "gomen"),
        ("お願い", "onegai"),
        ("本当", "hontou"),
        ("嘘", "uso"),
    ];
    for &(pat, rom) in COMPOUNDS {
        let len = pat.chars().count();
        if slice.len() >= len && pat.chars().zip(slice.iter()).all(|(a, &b)| a == b) {
            return Some((len, rom));
        }
    }
    None
}

fn common_kanji(c: char) -> Option<&'static str> {
    match c {
        '愛' => Some("ai"), '恋' => Some("koi"), '心' => Some("kokoro"), '君' => Some("kimi"),
        '僕' => Some("boku"), '私' => Some("watashi"), '俺' => Some("ore"), '夢' => Some("yume"),
        '夜' => Some("yoru"), '空' => Some("sora"), '星' => Some("hoshi"), '月' => Some("tsuki"),
        '光' => Some("hikari"), '闇' => Some("yami"), '涙' => Some("namida"), '声' => Some("koe"),
        '手' => Some("te"), '目' => Some("me"), '花' => Some("hana"), '風' => Some("kaze"),
        '雨' => Some("ame"), '雪' => Some("yuki"), '海' => Some("umi"), '世' => Some("se"), '界' => Some("kai"),
        '今' => Some("ima"), '時' => Some("toki"), '日' => Some("hi"), '朝' => Some("asa"),
        '昼' => Some("hiru"), '夕' => Some("yuu"), '晩' => Some("ban"), '年' => Some("nen"),
        '人' => Some("hito"), '誰' => Some("dare"), '何' => Some("nani"), '忘' => Some("wasu"),
        '好' => Some("su"), '見' => Some("mi"), '言' => Some("i"), '思' => Some("omo"),
        '知' => Some("shi"), '行' => Some("i"), '来' => Some("ku"), '待' => Some("ma"),
        '笑' => Some("wara"), '泣' => Some("na"), '歌' => Some("uta"), '音' => Some("oto"),
        '色' => Some("iro"), '夏' => Some("natsu"), '冬' => Some("fuyu"), '春' => Some("haru"),
        '秋' => Some("aki"), '永' => Some("ei"), '遠' => Some("en"), '命' => Some("inochi"), '道' => Some("michi"),
        '街' => Some("machi"), '部' => Some("he"), '屋' => Some("ya"), '名' => Some("na"), '前' => Some("mae"),
        '後' => Some("ato"), '上' => Some("ue"), '下' => Some("shita"), '中' => Some("naka"), '外' => Some("soto"),
        '右' => Some("migi"), '左' => Some("hidari"), '東' => Some("higashi"), '西' => Some("nishi"),
        '南' => Some("minami"), '北' => Some("kita"), '火' => Some("hi"), '水' => Some("mizu"),
        '木' => Some("ki"), '金' => Some("kane"), '土' => Some("tsuchi"), '天' => Some("ten"),
        '地' => Some("chi"), '死' => Some("shi"), '消' => Some("kie"),
        '生' => Some("i"), '活' => Some("katsu"), '動' => Some("ugo"), '止' => Some("to"),
        '飛' => Some("to"), '走' => Some("hashi"), '歩' => Some("aru"), '立' => Some("ta"),
        '座' => Some("suwa"), '眠' => Some("nemu"), '起' => Some("o"), '醒' => Some("sa"),
        '聞' => Some("ki"), '話' => Some("hana"), '読' => Some("yo"), '書' => Some("ka"),
        '描' => Some("ega"), '踊' => Some("odo"), '叫' => Some("sake"),
        '祈' => Some("ino"), '願' => Some("nega"), '信' => Some("shin"), '疑' => Some("utaga"),
        '認' => Some("mito"), '臆' => Some("oku"), '病' => Some("byou"), '過' => Some("ka"), '去' => Some("ko"),
        '現' => Some("gen"), '輪' => Some("rin"), '際' => Some("zai"), '痛' => Some("ita"),
        '傷' => Some("kizu"), '悲' => Some("kana"), '嬉' => Some("ure"), '怒' => Some("oko"),
        '寂' => Some("sabi"), '甘' => Some("ama"), '苦' => Some("kuru"), '辛' => Some("tsura"),
        '優' => Some("yasa"), '強' => Some("tsuyo"), '弱' => Some("yowa"), '大' => Some("oo"),
        '小' => Some("chii"), '高' => Some("taka"), '低' => Some("hiku"), '長' => Some("naga"),
        '短' => Some("miji"), '広' => Some("hiro"), '狭' => Some("sema"), '深' => Some("fuka"),
        '浅' => Some("asa"), '重' => Some("omo"), '軽' => Some("karu"), '暗' => Some("kura"),
        '明' => Some("aka"), '暖' => Some("atata"), '冷' => Some("tsume"), '熱' => Some("atsu"),
        '新' => Some("atara"), '古' => Some("furu"), '美' => Some("utsu"), '悪' => Some("waru"),
        '真' => Some("ma"), '嘘' => Some("uso"), '謎' => Some("nazo"), '鍵' => Some("kagi"),
        '扉' => Some("tobira"), '窓' => Some("mado"), '壁' => Some("kabe"), '床' => Some("yuka"),
        '鏡' => Some("kagami"), '影' => Some("kage"), '炎' => Some("honoo"), '灰' => Some("hai"),
        '砂' => Some("suna"), '波' => Some("nami"), '雲' => Some("kumo"), '雷' => Some("kaminari"),
        '虹' => Some("niji"), '翼' => Some("tsubasa"), '羽' => Some("hane"), '鳥' => Some("tori"),
        '猫' => Some("neko"), '犬' => Some("inu"), '桜' => Some("sakura"), '森' => Some("mori"),
        '山' => Some("yama"), '川' => Some("kawa"), '橋' => Some("hashi"), '駅' => Some("eki"),
        '車' => Some("kuruma"), '船' => Some("fune"), '旅' => Some("tabi"),
        '家' => Some("ie"), '国' => Some("kuni"), '町' => Some("machi"), '村' => Some("mura"),
        '神' => Some("kami"), '鬼' => Some("oni"), '魔' => Some("ma"), '法' => Some("hou"),
        '戦' => Some("tataka"), '勝' => Some("ka"), '負' => Some("ma"), '守' => Some("mamo"),
        '壊' => Some("kowa"), '創' => Some("tsuku"), '作' => Some("tsuku"), '届' => Some("todo"),
        '触' => Some("fure"), '抱' => Some("da"), '離' => Some("hana"), '繋' => Some("tsuna"),
        '結' => Some("musu"), '解' => Some("to"), '落' => Some("o"), '輝' => Some("kagaya"),
        '揺' => Some("yu"), '震' => Some("furu"), '響' => Some("hibi"), '溶' => Some("to"),
        '燃' => Some("mo"), '吹' => Some("fu"), '降' => Some("fu"), '晴' => Some("ha"),
        '曇' => Some("kumo"), '咲' => Some("sa"), '散' => Some("chi"), '枯' => Some("ka"),
        '一' => Some("ichi"), '二' => Some("ni"), '三' => Some("san"), '四' => Some("yon"),
        '五' => Some("go"), '六' => Some("roku"), '七' => Some("nana"), '八' => Some("hachi"),
        '九' => Some("kyuu"), '十' => Some("juu"), '百' => Some("hyaku"), '千' => Some("sen"),
        '万' => Some("man"), '無' => Some("mu"), '有' => Some("a"), '全' => Some("zen"),
        '半' => Some("han"), '別' => Some("betsu"), '同' => Some("ona"), '他' => Some("hoka"),
        '自' => Some("ji"), '分' => Some("bun"), '度' => Some("do"), '回' => Some("kai"),
        '顔' => Some("kao"), '瞳' => Some("hitomi"), '頬' => Some("hoho"), '肩' => Some("kata"),
        '胸' => Some("mune"), '背' => Some("se"), '足' => Some("ashi"), '指' => Some("yubi"),
        '髪' => Some("kami"), '血' => Some("chi"), '骨' => Some("hone"), '息' => Some("iki"),
        '白' => Some("shiro"), '黒' => Some("kuro"), '赤' => Some("aka"), '青' => Some("ao"),
        '黄' => Some("ki"), '緑' => Some("midori"), '紫' => Some("murasaki"), '銀' => Some("gin"),
        _ => None,
    }
}

fn cjk_fallback(c: char) -> Option<&'static str> {
    c.to_pinyin().map(|p| p.plain())
}

fn hangul_syllable(c: char) -> Option<String> {
    let cp = c as u32;
    if !(0xAC00..=0xD7A3).contains(&cp) {
        return None;
    }
    const INITIALS: [&str; 19] = [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ];
    const MEDIALS: [&str; 21] = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ];
    const FINALS: [&str; 28] = [
        "", "k", "k", "k", "n", "n", "n", "t", "l", "l", "l", "l", "l", "l", "l", "l", "m", "p",
        "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t",
    ];
    let idx = (cp - 0xAC00) as usize;
    let init = idx / 588;
    let med = (idx % 588) / 28;
    let fin = idx % 28;
    Some(format!("{}{}{}", INITIALS[init], MEDIALS[med], FINALS[fin]))
}

fn cyrillic_char(c: char) -> Option<&'static str> {
    match c {
        'А' => Some("A"), 'Б' => Some("B"), 'В' => Some("V"), 'Г' => Some("G"), 'Д' => Some("D"),
        'Е' => Some("E"), 'Ё' => Some("Yo"), 'Ж' => Some("Zh"), 'З' => Some("Z"), 'И' => Some("I"),
        'Й' => Some("Y"), 'К' => Some("K"), 'Л' => Some("L"), 'М' => Some("M"), 'Н' => Some("N"),
        'О' => Some("O"), 'П' => Some("P"), 'Р' => Some("R"), 'С' => Some("S"), 'Т' => Some("T"),
        'У' => Some("U"), 'Ф' => Some("F"), 'Х' => Some("Kh"), 'Ц' => Some("Ts"), 'Ч' => Some("Ch"),
        'Ш' => Some("Sh"), 'Щ' => Some("Shch"), 'Ъ' => Some(""), 'Ы' => Some("Y"), 'Ь' => Some(""),
        'Э' => Some("E"), 'Ю' => Some("Yu"), 'Я' => Some("Ya"),
        'а' => Some("a"), 'б' => Some("b"), 'в' => Some("v"), 'г' => Some("g"), 'д' => Some("d"),
        'е' => Some("e"), 'ё' => Some("yo"), 'ж' => Some("zh"), 'з' => Some("z"), 'и' => Some("i"),
        'й' => Some("y"), 'к' => Some("k"), 'л' => Some("l"), 'м' => Some("m"), 'н' => Some("n"),
        'о' => Some("o"), 'п' => Some("p"), 'р' => Some("r"), 'с' => Some("s"), 'т' => Some("t"),
        'у' => Some("u"), 'ф' => Some("f"), 'х' => Some("kh"), 'ц' => Some("ts"), 'ч' => Some("ch"),
        'ш' => Some("sh"), 'щ' => Some("shch"), 'ъ' => Some(""), 'ы' => Some("y"), 'ь' => Some(""),
        'э' => Some("e"), 'ю' => Some("yu"), 'я' => Some("ya"),
        'І' => Some("I"), 'і' => Some("i"), 'Ї' => Some("Yi"), 'ї' => Some("yi"), 'Є' => Some("Ye"), 'є' => Some("ye"),
        _ => None,
    }
}

fn greek_char(c: char) -> Option<&'static str> {
    match c {
        'Α' | 'Ά' => Some("A"), 'Β' => Some("V"), 'Γ' => Some("G"), 'Δ' => Some("D"), 'Ε' | 'Έ' => Some("E"),
        'Ζ' => Some("Z"), 'Η' | 'Ή' => Some("I"), 'Θ' => Some("Th"), 'Ι' | 'Ί' => Some("I"), 'Κ' => Some("K"),
        'Λ' => Some("L"), 'Μ' => Some("M"), 'Ν' => Some("N"), 'Ξ' => Some("X"), 'Ο' | 'Ό' => Some("O"),
        'Π' => Some("P"), 'Ρ' => Some("R"), 'Σ' => Some("S"), 'Τ' => Some("T"), 'Υ' | 'Ύ' => Some("Y"),
        'Φ' => Some("F"), 'Χ' => Some("Ch"), 'Ψ' => Some("Ps"), 'Ω' | 'Ώ' => Some("O"),
        'α' | 'ά' => Some("a"), 'β' => Some("v"), 'γ' => Some("g"), 'δ' => Some("d"), 'ε' | 'έ' => Some("e"),
        'ζ' => Some("z"), 'η' | 'ή' => Some("i"), 'θ' => Some("th"), 'ι' | 'ί' | 'ϊ' => Some("i"), 'κ' => Some("k"),
        'λ' => Some("l"), 'μ' => Some("m"), 'ν' => Some("n"), 'ξ' => Some("x"), 'ο' | 'ό' => Some("o"),
        'π' => Some("p"), 'ρ' => Some("r"), 'σ' | 'ς' => Some("s"), 'τ' => Some("t"), 'υ' | 'ύ' => Some("y"),
        'φ' => Some("f"), 'χ' => Some("ch"), 'ψ' => Some("ps"), 'ω' | 'ώ' => Some("o"),
        _ => None,
    }
}

fn arabic_char(c: char) -> Option<&'static str> {
    match c {
        'ا' | 'أ' | 'إ' | 'آ' => Some("a"), 'ب' => Some("b"), 'ت' => Some("t"), 'ث' => Some("th"),
        'ج' => Some("j"), 'ح' => Some("h"), 'خ' => Some("kh"), 'د' => Some("d"), 'ذ' => Some("dh"),
        'ر' => Some("r"), 'ز' => Some("z"), 'س' => Some("s"), 'ش' => Some("sh"), 'ص' => Some("s"),
        'ض' => Some("d"), 'ط' => Some("t"), 'ظ' => Some("z"), 'ع' => Some("a"), 'غ' => Some("gh"),
        'ف' => Some("f"), 'ق' => Some("q"), 'ك' => Some("k"), 'ل' => Some("l"), 'م' => Some("m"),
        'ن' => Some("n"), 'ه' => Some("h"), 'و' => Some("w"), 'ي' | 'ى' => Some("y"), 'ة' => Some("a"),
        'ء' => Some("'"), 'َ' => Some("a"), 'ِ' => Some("i"), 'ُ' => Some("u"),
        _ => None,
    }
}

pub fn romanize_line(text: &str) -> Option<String> {
    romanize_line_with_hint(text, has_kana(text))
}

pub fn romanize_line_with_hint(text: &str, prefer_japanese: bool) -> Option<String> {
    if !has_non_latin(text) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() * 2);
    let mut i = 0usize;
    let mut double_next = false;
    let mut changed = false;

    while i < chars.len() {
        let raw = chars[i];
        let h = kata_to_hira(raw);

        if h == 'っ' {
            double_next = true;
            changed = true;
            i += 1;
            continue;
        }
        if raw == 'ー' {
            if let Some(last) = out.chars().last() {
                if matches!(last, 'a' | 'e' | 'i' | 'o' | 'u') {
                    out.push(last);
                    changed = true;
                }
            }
            i += 1;
            continue;
        }

        if prefer_japanese {
            if let Some((adv, comp)) = match_ja_compound(&chars[i..]) {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push_str(comp);
                double_next = false;
                changed = true;
                i += adv;
                if i < chars.len() && !chars[i].is_whitespace() {
                    out.push(' ');
                }
                continue;
            }
        }

        if i + 1 < chars.len() {
            let next_h = kata_to_hira(chars[i + 1]);
            if let Some(di) = kana_digraph(h, next_h) {
                if double_next {
                    if let Some(fc) = di.chars().next() {
                        out.push(fc);
                    }
                    double_next = false;
                }
                out.push_str(di);
                changed = true;
                i += 2;
                continue;
            }
        }

        if let Some(rom) = kana_single(h) {
            if double_next {
                if let Some(fc) = rom.chars().next() {
                    out.push(fc);
                }
                double_next = false;
            }
            out.push_str(rom);
            changed = true;
            i += 1;
            continue;
        }

        if prefer_japanese {
            if let Some(k) = common_kanji(raw) {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push_str(k);
                double_next = false;
                changed = true;
                i += 1;
                continue;
            }
        }

        if let Some(han) = hangul_syllable(raw) {
            out.push_str(&han);
            changed = true;
            i += 1;
            continue;
        }

        if let Some(py) = cjk_fallback(raw) {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(py);
            double_next = false;
            changed = true;
            i += 1;
            continue;
        }

        if let Some(cyr) = cyrillic_char(raw) {
            out.push_str(cyr);
            changed = true;
            i += 1;
            continue;
        }

        if let Some(gr) = greek_char(raw) {
            out.push_str(gr);
            changed = true;
            i += 1;
            continue;
        }

        if let Some(ar) = arabic_char(raw) {
            out.push_str(ar);
            changed = true;
            i += 1;
            continue;
        }

        double_next = false;
        out.push(raw);
        i += 1;
    }

    if !changed {
        return None;
    }
    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() || cleaned == text.trim() {
        None
    } else {
        Some(cleaned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_romanize_japanese_kana() {
        assert_eq!(romanize_line("こんにちは せかい").as_deref(), Some("konnichiha sekai"));
        assert_eq!(romanize_line("シャイニング スター").as_deref(), Some("shainingu sutaa"));
    }

    #[test]
    fn test_romanize_korean_hangul() {
        assert_eq!(romanize_line("사랑해").as_deref(), Some("saranghae"));
        assert_eq!(romanize_line("안녕하세요").as_deref(), Some("annyeonghaseyo"));
    }

    #[test]
    fn test_romanize_cyrillic_and_greek() {
        assert_eq!(romanize_line("Привет мир").as_deref(), Some("Privet mir"));
        assert_eq!(romanize_line("Καλημέρα").as_deref(), Some("Kalimera"));
    }

    #[test]
    fn test_romanize_english_returns_none() {
        assert_eq!(romanize_line("Hello world"), None);
    }

    #[test]
    fn test_romanize_japanese_kanji_mix() {
        let rom = romanize_line("認めていた臆病な過去").unwrap();
        assert!(!has_non_latin(&rom), "unromanized chars left: {}", rom);
        assert!(rom.contains("mitomete") && rom.contains("okubyou") && rom.contains("kako"), "got: {}", rom);
    }
}
