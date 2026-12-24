mod common;

use std::collections::HashMap;

use common::{Files, novel, novel_sections, sections, tags, unzip, zip};
use huangnotes_doc::{FormatError, ImportedSource, epub};

const ID: &str = "0b7c1f0e-3a52-4c6d-9d3e-5f1f2a3b4c5d";

fn book() -> Vec<u8> {
    epub::write(&novel(), &Files, ID, "2026-12-24T10:00:00Z").unwrap()
}

#[test]
fn a_novel_comes_back_whole() {
    let found = epub::read(&book()).unwrap();
    assert_eq!(found.title.as_deref(), Some("Bến cảng <cũ> & \"mới\""));
    assert_eq!(found.author.as_deref(), Some("Hoàng Mai"));
    let mut want = novel_sections();
    for (_, _, text) in &mut want {
        *text = text
            .replace("image still", "image import:1")
            .replace("image moving", "image import:2")
            .replace("video clip", "video import:3");
    }
    let got = sections(&found);
    for (got, want) in got.iter().zip(&want) {
        assert_eq!(got, want);
    }
    assert_eq!(got.len(), want.len());
    let keys: Vec<&str> = found.media.iter().map(|media| media.key.as_str()).collect();
    assert_eq!(keys, ["1", "2", "3", "cover"]);
    assert!(matches!(&found.media[1].source, ImportedSource::Bytes(b) if *b == common::animated_webp()));
}

#[test]
fn the_package_holds_together() {
    let bytes = book();
    assert_eq!(bytes, book(), "the same book gives the same bytes");
    // Local header: no compression, no extra field, then name and content.
    assert_eq!(bytes[8..10], [0, 0]);
    assert_eq!(bytes[28..30], [0, 0]);
    assert_eq!(&bytes[30..58], b"mimetypeapplication/epub+zip");

    let parts: HashMap<String, Vec<u8>> = unzip(&bytes).into_iter().collect();
    let get =
        |attrs: &[(String, String)], name: &str| attrs.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone());
    let opf = tags("package.opf", &parts["EPUB/package.opf"]);
    let mut items = HashMap::new();
    for (_, attrs) in opf.iter().filter(|(name, _)| name == "item") {
        let href = get(attrs, "href").unwrap();
        assert!(parts.contains_key(&format!("EPUB/{href}")), "{href}");
        let old = items.insert(get(attrs, "id").unwrap(), (href, get(attrs, "media-type").unwrap()));
        assert!(old.is_none());
    }
    assert_eq!(items.len() + 3, parts.len(), "every file is listed");
    let spine: Vec<String> = opf
        .iter()
        .filter(|(name, _)| name == "itemref")
        .map(|(_, attrs)| items[&get(attrs, "idref").unwrap()].0.clone())
        .collect();
    assert_eq!(
        spine,
        [
            "cover.xhtml",
            "title.xhtml",
            "chapter-001.xhtml",
            "chapter-002.xhtml",
            "chapter-003.xhtml",
            "chapter-004.xhtml",
            "chapter-005.xhtml"
        ]
    );
    let types: Vec<&str> = {
        let mut types: Vec<&str> = items.values().map(|(_, mime)| mime.as_str()).collect();
        types.sort_unstable();
        types.dedup();
        types
    };
    assert_eq!(
        types,
        [
            "application/x-dtbncx+xml",
            "application/xhtml+xml",
            "image/jpeg",
            "image/png",
            "image/webp",
            "text/css",
            "video/mp4"
        ]
    );

    // Every id is there once, and every link and address leads somewhere.
    let mut ids: HashMap<String, Vec<String>> = HashMap::new();
    let pages: Vec<&String> =
        parts.keys().filter(|name| [".xhtml", ".ncx", ".opf"].iter().any(|end| name.ends_with(end))).collect();
    for &name in &pages {
        let own: Vec<String> = tags(name, &parts[name]).iter().filter_map(|(_, attrs)| get(attrs, "id")).collect();
        let mut unique = own.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), own.len(), "{name}");
        ids.insert(name.clone(), own);
    }
    for &name in &pages {
        for (tag, attrs) in tags(name, &parts[name]) {
            if tag == "img" {
                assert!(get(&attrs, "alt").is_some());
            }
            for target in ["href", "src"].iter().filter_map(|attr| get(&attrs, attr)) {
                if target.starts_with("https:") {
                    continue;
                }
                let (path, id) = target.split_once('#').unwrap_or((&target, ""));
                let path = if path.is_empty() { name.clone() } else { format!("EPUB/{path}") };
                assert!(parts.contains_key(&path), "{name}: {target}");
                assert!(id.is_empty() || ids[&path].iter().any(|known| known == id), "{name}: {target}");
            }
        }
    }

    let text = |name: &str| String::from_utf8(parts[name].clone()).unwrap();
    let opf = text("EPUB/package.opf");
    for line in [
        "<dc:identifier id=\"book-id\">urn:uuid:0b7c1f0e-3a52-4c6d-9d3e-5f1f2a3b4c5d</dc:identifier>",
        "<dc:title id=\"book-title\">Bến cảng &lt;cũ&gt; &amp; &quot;mới&quot;</dc:title>",
        "<dc:language>vi</dc:language>",
        "<meta property=\"dcterms:modified\">2026-12-24T10:00:00Z</meta>",
        "properties=\"cover-image\"",
    ] {
        assert!(opf.contains(line), "{line}");
    }
    assert!(text("EPUB/toc.ncx").contains("content=\"urn:uuid:0b7c1f0e"));
    let chapter = text("EPUB/chapter-003.xhtml");
    for piece in [
        "xml:lang=\"vi\"",
        "<a epub:type=\"noteref\" role=\"doc-noteref\" href=\"#fn1\" id=\"fnref1\">1</a>",
        "<aside epub:type=\"footnote\" role=\"doc-footnote\" id=\"fn1\">",
        "Một ghi chú &amp; &lt;hai&gt;.<br />Second line.",
        // The scene that continues the chapter.
        "<p class=\"scene-break\">* * *</p>\n<p>A scene that continues the chapter.</p>",
    ] {
        assert!(chapter.contains(piece), "{piece}\n{chapter}");
    }
    assert!(!chapter.contains("PRIVATE") && !chapter.contains("note:"));
    assert!(text("EPUB/chapter-004.xhtml").contains("<ruby>東京<rp>(</rp><rt>とうきょう</rt><rp>)</rp></ruby>"));
    // Chapters lie inside their part.
    let nav: String = text("EPUB/nav.xhtml").split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        nav.contains("Bến cảng</a> <ol> <li><a href=\"chapter-003.xhtml\">Chương 1: Trời đã sáng</a></li>"),
        "{nav}"
    );
}

const CONTAINER: (&str, &str) = (
    "META-INF/container.xml",
    "<container><rootfiles><rootfile full-path='OEBPS/content.opf'/></rootfiles></container>",
);

#[test]
fn reads_an_older_book_with_titles_only_in_its_contents() {
    // EPUB 2 the way converters write it: italics and titles are classes, a
    // chapter is cut in two files, and notes have a page of their own.
    let page = |body: &str| {
        format!(
            "<?xml version='1.0' encoding='utf-8'?><html xmlns='http://www.w3.org/1999/xhtml'><head><title/>\
             <link href='../style.css' rel='stylesheet' type='text/css'/></head><body class='calibre'>{body}</body></html>"
        )
    };
    let bytes = zip(&[
        CONTAINER,
        (
            "OEBPS/content.opf",
            "<package version='2.0'><metadata xmlns:dc='x' xmlns:opf='y'><dc:title>The Harbour</dc:title>\
            <dc:creator opf:role='aut'>Mai Tran</dc:creator><dc:creator opf:role='ill'>Lan</dc:creator><meta name='cover' content='pic'/></metadata>\
            <manifest><item id='ncx' href='toc.ncx' media-type='application/x-dtbncx+xml'/>\
            <item id='pic' href='images/Cover.jpg' media-type='image/jpeg'/>\
            <item id='p0' href='text/cover.xhtml' media-type='application/xhtml+xml'/>\
            <item id='pt' href='text/title.xhtml' media-type='application/xhtml+xml'/>\
            <item id='pc' href='text/contents.xhtml' media-type='application/xhtml+xml'/>\
            <item id='p1' href='text/one%201.xhtml' media-type='application/xhtml+xml'/>\
            <item id='p2' href='text/one2.xhtml' media-type='application/xhtml+xml'/>\
            <item id='p3' href='text/two.xhtml' media-type='application/xhtml+xml'/>\
            <item id='gone' href='text/gone.xhtml' media-type='application/xhtml+xml'/>\
            <item id='pn' href='text/notes.xhtml' media-type='application/xhtml+xml'/></manifest>\
            <spine toc='ncx'><itemref idref='p0'/><itemref idref='pt'/><itemref idref='pc'/><itemref idref='p1'/><itemref idref='p2'/>\
            <itemref idref='p3'/><itemref idref='gone'/><itemref idref='pn' linear='no'/></spine></package>",
        ),
        (
            "OEBPS/toc.ncx",
            "<ncx><navMap><navPoint><navLabel><text>Part One</text></navLabel><content src='text/one%201.xhtml'/>\
            <navPoint><navLabel><text>1. Rain</text></navLabel><content src='text/one%201.xhtml#c1'/></navPoint>\
            <navPoint><navLabel><text>Chapter 2</text></navLabel><content src='text/two.xhtml'/></navPoint></navPoint>\
            <navPoint><navLabel><text>Notes</text></navLabel><content src='text/notes.xhtml'/></navPoint></navMap></ncx>",
        ),
        (
            "OEBPS/style.css",
            ".it { font-style: italic } .t { text-align: center; font-weight: bold } .sup { vertical-align: super }",
        ),
        ("OEBPS/images/cover.jpg", "\u{1}\u{2}\u{3}"),
        ("OEBPS/text/cover.xhtml", &page("<svg xmlns:xlink='z'><image xlink:href='../images/Cover.jpg'/></svg>")),
        ("OEBPS/text/title.xhtml", &page("<h1>THE HARBOUR</h1><p>by Mai Tran</p>")),
        (
            "OEBPS/text/contents.xhtml",
            &page(
                "<h2>Contents</h2><p><a href='one%201.xhtml'>Part One</a></p>\
            <p><a href='one%201.xhtml#c1'>1. Rain</a></p><p><a href='two.xhtml'>Chapter 2</a></p>",
            ),
        ),
        (
            "OEBPS/text/one 1.xhtml",
            &page(
                "<p class='t'>PART ONE</p><a id='c1'/><p class='t'>1</p><p class='t'>Rain</p>\
            <p>It <span class='it'>poured</span>.<a href='notes.xhtml#n1' id='r1' class='sup'>1</a> She&nbsp;ran.</p>",
            ),
        ),
        (
            "OEBPS/text/one2.xhtml",
            &page("<p>Still the first chapter.</p><h3>A letter</h3><p>Dear Lan</p><h4>PS</h4><p>Come.</p>"),
        ),
        (
            "OEBPS/text/two.xhtml",
            &page("<h2>The Storm</h2><p>Wind.<a href='notes.xhtml#n2'><span class='sup'>2</span></a></p>"),
        ),
        (
            "OEBPS/text/notes.xhtml",
            &page(
                "<h2>Notes</h2><p id='n1'><a href='one%201.xhtml#r1'>1</a>. A cloudburst.</p>\
            <p><a id='n2'/>2 From the <i>west</i>.</p>",
            ),
        ),
    ]);
    let found = epub::read(&bytes).unwrap();
    assert_eq!(found.title.as_deref(), Some("The Harbour"));
    assert_eq!(found.author.as_deref(), Some("Mai Tran"));
    let want = [
        (1, "Part One", ""),
        (
            2,
            "1. Rain",
            "p: It {italic|poured}.^[A cloudburst.] She\u{a0}ran.\np: Still the first chapter.\n\
             h1: A letter\np: Dear Lan\nh2: PS\np: Come.\n",
        ),
        (2, "Chapter 2: The Storm", "p: Wind.^[From the west.]\n"),
        (1, "Notes", ""),
    ];
    let got = sections(&found);
    let got: Vec<(u8, &str, &str)> = got.iter().map(|(l, t, d)| (*l, t.as_str(), d.as_str())).collect();
    assert_eq!(got, want);
    assert_eq!(found.media.len(), 1);
    assert_eq!((found.media[0].key.as_str(), found.media[0].name.as_str()), ("cover", "Cover.jpg"));
}

/// What becomes of a book called "The Harbour" with these pages: `# title` with
/// a sign for each level, and the text. In the contents the lines are
/// `level page title`. A page whose name begins with "x" is not in the spine.
fn chapters(contents: &[&str], pages: &[(&str, &str)]) -> String {
    let entry = |line: &&str| {
        let mut parts = line.splitn(3, ' ');
        let (level, page, title) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
        (
            level.parse::<usize>().unwrap(),
            format!("<navPoint><navLabel><text>{title}</text></navLabel><content src='{page}'/>"),
        )
    };
    let mut ncx = String::from("<ncx><navMap>");
    let mut open = 0;
    for (level, point) in contents.iter().map(entry) {
        ncx.push_str(&"</navPoint>".repeat(open + 1 - level.min(open + 1)));
        ncx.push_str(&point);
        open = level;
    }
    ncx.push_str(&("</navPoint>".repeat(open) + "</navMap></ncx>"));
    let item =
        |(name, _): &(&str, &str)| format!("<item id='{name}' href='{name}' media-type='application/xhtml+xml'/>");
    let items: String = pages.iter().map(item).collect();
    let in_spine = pages.iter().filter(|(name, _)| !name.starts_with('x'));
    let spine: String = in_spine.map(|(name, _)| format!("<itemref idref='{name}'/>")).collect();
    let opf = format!(
        "<package><metadata><dc:title>The Harbour</dc:title></metadata><manifest>{items}\
         <item id='ncx' href='toc.ncx' media-type='application/x-dtbncx+xml'/></manifest><spine toc='ncx'>{spine}</spine></package>"
    );
    let names: Vec<String> = pages.iter().map(|(name, _)| format!("OEBPS/{name}")).collect();
    let mut files = vec![CONTAINER, ("OEBPS/content.opf", opf.as_str()), ("OEBPS/toc.ncx", ncx.as_str())];
    files.extend(names.iter().map(String::as_str).zip(pages.iter().map(|(_, page)| *page)));
    let found = epub::read(&zip(&files)).unwrap();
    assert_eq!(found.title.as_deref(), Some("The Harbour"));
    let show = |(level, title, text): (u8, String, String)| format!("{} {title}\n{text}", "#".repeat(level.into()));
    sections(&found).into_iter().map(show).collect()
}

#[test]
fn finds_the_title_of_the_contents_in_the_page() {
    let end = ("b", "<p>The end.</p>");
    for (label, page, want) in [
        // Written in another way.
        (
            "Chapter 1: Rain",
            "<p class='n'>CHAPTER ONE</p><p class='t'>RAIN</p><p>Text.</p>",
            "# Chapter 1: Rain\np: Text.\n",
        ),
        ("第一章 夜雨", "<h2>第一章</h2><h3>夜雨</h3><p>夜深了。</p>", "# 第一章 夜雨\np: 夜深了。\n"),
        ("1", "<p>One</p><p>One day it rained.</p>", "# 1\np: One day it rained.\n"),
        // One of the two says more.
        ("Chương 1", "<h2>Chương 1: Trời đã sáng</h2><p>Text.</p>", "# Chương 1: Trời đã sáng\np: Text.\n"),
        ("Chapter 1 – Rain", "<h2>Rain</h2><p>Text.</p>", "# Chapter 1 – Rain\np: Text.\n"),
        ("Rain", "<p>Chapter One</p><p>Text that goes on.</p>", "# Chapter One: Rain\np: Text that goes on.\n"),
        ("Rain", "<p>The Harbour</p><h2>1</h2><h2>Rain</h2><p>Text.</p>", "# 1 Rain\np: The Harbour\np: Text.\n"),
        // The first words of the text are no title.
        ("Nothing", "<p>“No.”</p><p>She left.</p>", "# Nothing\np: “No.”\np: She left.\n"),
        ("Rain", "<p>“Rain.”</p><p>She left.</p>", "# Rain\np: “Rain.”\np: She left.\n"),
        // Headings of scenes stay in the chapter.
        (
            "Chapter 1",
            "<h1>Chapter 1</h1><h2>Monday</h2><p>Text.</p><h2>Tuesday</h2><p>More.</p>",
            "# Chapter 1\nh1: Monday\np: Text.\nh1: Tuesday\np: More.\n",
        ),
        // A part that the contents leave out.
        (
            "Chapter 1: Rain",
            "<h1>PART ONE</h1><h1>THE HARBOUR</h1><h2>Chapter 1</h2><h2>Rain</h2><p>Text.</p>",
            "# PART ONE: THE HARBOUR\n# Chapter 1: Rain\np: Text.\n",
        ),
    ] {
        let got = chapters(&[&format!("1 a {label}"), "1 b End"], &[("a", page), end]);
        assert_eq!(got, format!("{want}# End\np: The end.\n"));
    }
}

#[test]
fn follows_contents_of_every_shape() {
    // A part and its first chapter lead to the same page.
    let pages = [("a", "<h1>PART ONE</h1><h2>Rain</h2><p>Text.</p>"), ("b", "<h2>Sun</h2><p>More.</p>")];
    let got = chapters(&["1 a Part One", "2 a Rain", "2 b Sun"], &pages);
    assert_eq!(got, "# Part One\n## Rain\np: Text.\n## Sun\np: More.\n");
    let got = chapters(&["1 a Part One", "1 a Rain", "1 b Sun"], &pages);
    assert_eq!(got, "# Part One\n# Rain\np: Text.\n# Sun\np: More.\n");
    // The title of the book is above the chapters, which have headings inside.
    let pages = [
        ("a", "<h1>The Harbour</h1><h2 id='c'>Rain</h2><p>Text.</p><h3>Monday</h3><p>More.</p>"),
        ("b", "<h2>Sun</h2><p>End.</p>"),
    ];
    let got = chapters(&["1 a The Harbour", "2 a#c Rain", "2 b Sun"], &pages);
    assert_eq!(got, "# Rain\np: Text.\nh1: Monday\np: More.\n# Sun\np: End.\n");
    // The chapters are not in it.
    let pages = [
        ("a", "<h1>Part One</h1><h2>Chapter 1</h2><h3>Rain</h3><p>One.</p><h2>Chapter 2</h2><h3>Sun</h3><p>Two.</p>"),
        ("b", "<h1>Part Two</h1><h2>Chapter 3</h2><h3>Wind</h3><p>Three.</p>"),
    ];
    let got = chapters(&["1 a Part One", "1 b Part Two"], &pages);
    assert_eq!(
        got,
        "# Part One\n## Chapter 1: Rain\np: One.\n## Chapter 2: Sun\np: Two.\n# Part Two\n## Chapter 3: Wind\np: Three.\n"
    );
    // The anchor stands below the title, and a story is named like the book.
    let long = format!("<h2>Rain</h2><p id='c'>{}</p>", "It rained. ".repeat(300));
    let pages =
        [("t", "<h1>The Harbour</h1>"), ("a", &long), ("b", "<h2>The Harbour</h2>"), ("c", "<p>The story.</p>")];
    let got = chapters(&["1 a#c Rain", "1 b The Harbour"], &pages);
    assert!(got.starts_with("# Rain\np: It rained.") && got.ends_with("# The Harbour\np: The story.\n"), "{got}");
}

#[test]
fn takes_notes_from_pages_outside_the_spine() {
    let pages = [
        ("a", "<h2>Rain</h2><p>Text<sup><a href='xnotes#n'>1</a></sup> and <a href='xmap'>a map</a>.</p>"),
        ("b", "<h2>Sun</h2><p>More.</p>"),
        ("xnotes", "<h2>Notes</h2><p id='n'>1. Heavy rain.</p>"),
        ("xmap", "<p>The map.</p>"),
        ("xdraft", "<p>Nothing leads here.</p>"),
    ];
    let got = chapters(&["1 a Rain", "1 b Sun"], &pages);
    assert_eq!(got, "# Rain\np: Text^[Heavy rain.] and a map.\n# Sun\np: More.\np: The map.\n");
}

#[test]
fn reads_a_book_without_a_table_of_contents() {
    let bytes = zip(&[
        CONTAINER,
        (
            "OEBPS/content.opf",
            "<package><metadata><dc:title>X</dc:title></metadata><manifest>\
            <item id='a' href='a.html' media-type='text/html'/><item id='b' href='b.html' media-type='text/html'/></manifest>\
            <spine><itemref idref='a'/><itemref idref='b'/></spine></package>",
        ),
        ("OEBPS/a.html", "<h1>Chapter 1</h1><h2>Rain</h2><p>a"),
        ("OEBPS/b.html", "<h1>Chapter 2</h1><h2>Sun</h2><p>b<img src='gone.png'>"),
    ]);
    let got = sections(&epub::read(&bytes).unwrap());
    assert_eq!(got, [(1, "Chapter 1: Rain".into(), "p: a\n".into()), (1, "Chapter 2: Sun".into(), "p: b\n".into())]);
}

#[test]
fn says_what_is_wrong() {
    let opf = (
        "OEBPS/content.opf",
        "<package><manifest><item id='a' href='a.xhtml' media-type='application/xhtml+xml'/></manifest>\
        <spine><itemref idref='a'/></spine></package>",
    );
    let locked = (
        "META-INF/encryption.xml",
        "<encryption><EncryptedData><CipherData><CipherReference URI='OEBPS/a.xhtml'/></CipherData></EncryptedData></encryption>",
    );
    assert!(matches!(epub::read(b"%PDF-1.7"), Err(FormatError::NotEpub)));
    assert!(matches!(epub::read(&zip(&[("word/document.xml", "<a/>")])), Err(FormatError::NotEpub)));
    assert!(matches!(epub::read(&zip(&[CONTAINER])), Err(FormatError::Missing(_))));
    assert!(matches!(epub::read(&zip(&[CONTAINER, opf, locked])), Err(FormatError::Protected)));
    assert!(matches!(epub::read(&zip(&[CONTAINER, opf])), Err(FormatError::Missing(page)) if page == "OEBPS/a.xhtml"));
    assert!(matches!(
        epub::read(&zip(&[CONTAINER, ("OEBPS/content.opf", "<package><a></package>")])),
        Err(FormatError::Damaged(_))
    ));
}
