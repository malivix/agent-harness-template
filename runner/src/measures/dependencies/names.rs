//! How the name in an import and the name of its package belong together.

use std::collections::BTreeSet;

use crate::engine::{Family, STANDARD};

/// How an import fits a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fit {
    No,
    /// The names are alike, and only the package itself could say whether it brings the module.
    Maybe,
    Yes,
}

/// Python modules whose package has another name. Every package can bring any module, so this
/// holds only the common ones, and names that are alike are a doubt without it.
const PYTHON: &str = "\
    Crypto=pycryptodome Cryptodome=pycryptodomex IPython=ipython Levenshtein=python-levenshtein \
    MySQLdb=mysqlclient OpenSSL=pyopenssl PIL=pillow Xlib=python-xlib _pytest=pytest \
    antlr4=antlr4-python3-runtime apiclient=google-api-python-client attr=attrs bs4=beautifulsoup4 bson=pymongo cairo=pycairo \
    community=python-louvain     corsheaders=django-cors-headers cv2=opencv-python cv2=opencv-python-headless \
    cv2=opencv-contrib-python cv2=opencv-contrib-python-headless dateutil=python-dateutil \
    debug_toolbar=django-debug-toolbar discord=py-cord dns=dnspython docx=python-docx dotenv=python-dotenv \
    environ=django-environ faiss=faiss-cpu faiss=faiss-gpu fitz=pymupdf gi=pygobject \
    git=gitpython github=pygithub google.oauth2=google-auth google.protobuf=protobuf googleapiclient=google-api-python-client gridfs=pymongo grpc=grpcio \
    grpc_status=grpcio-status imblearn=imbalanced-learn jose=python-jose jwt=pyjwt kafka=kafka-python ldap=python-ldap \
    magic=python-magic markdown_it=markdown-it-py memcache=python-memcached \
    mpl_toolkits=matplotlib multipart=python-multipart nacl=pynacl onelogin=python3-saml osgeo=gdal past=future pkg_resources=setuptools playhouse=peewee \
    pptx=python-pptx psycopg2=psycopg2-binary pylab=matplotlib pymdownx=pymdown-extensions pythoncom=pywin32 pyximport=cython \
    pywintypes=pywin32 rest_framework=djangorestframework ruamel.yaml=ruamel-yaml \
    serial=pyserial skimage=scikit-image sklearn=scikit-learn slugify=python-slugify \
    snappy=python-snappy socks=pysocks speech_recognition=speechrecognition \
    telegram=python-telegram-bot tlz=toolz tlz=cytoolz umap=umap-learn usb=pyusb websocket=websocket-client \
    win32api=pywin32 win32com=pywin32 win32con=pywin32 win32file=pywin32 win32gui=pywin32 \
    wx=wxpython xdist=pytest-xdist yaml=pyyaml zmq=pyzmq";

/// The package that an import names, as an import writes it: `a.b` in Python, the package without
/// the path in it in a script, the whole path in Go. `None` for what no manifest has to name: a part
/// of the language, an address, or a name that only a tool gives a meaning.
pub(super) fn package_of(family: Family, path: &str) -> Option<&str> {
    match family {
        // Cargo gives Rust its packages: one that is not declared leads nowhere.
        Family::Rust => path.split("::").find(|part| !part.is_empty()),
        Family::Python => {
            let first = path.split('.').next().unwrap_or(path);
            (!first.is_empty() && !STANDARD.python.contains(first)).then_some(path)
        }
        Family::Script => {
            let is_odd = path.starts_with(['.', '/', '#', '~', '$'])
                || path.contains([':', '?', '!'])
                || path.split('.').next_back() == Some("css");
            let ends = if path.starts_with('@') { 2 } else { 1 };
            let mut slashes = path.match_indices('/').map(|(at, _)| at);
            let name = slashes.nth(ends - 1).map_or(path, |end| &path[..end]);
            let is_whole =
                !name.starts_with('@') || (name.contains('/') && !name.starts_with("@/"));
            // `bun` is a part of the program of that name.
            let is_own = STANDARD.node.contains(name) || name == "bun";
            (!is_odd && is_whole && !is_own).then_some(name)
        }
        Family::Go => path.split('/').next()?.contains('.').then_some(path),
    }
}

/// True for a name that no manifest has to hold though it leads out of the project: what the program
/// around the code brings, and what only a bundler gives a meaning. A package of npm has no capital
/// letter (<https://docs.npmjs.com/cli/configuring-npm/package-json#name>).
pub(super) fn is_of_host(family: Family, package: &str) -> bool {
    match family {
        Family::Rust | Family::Go => false,
        Family::Python => matches!(first_of(package), "pip" | "pkg_resources" | "setuptools"),
        Family::Script => {
            let is_known = matches!(package, "client-only" | "server-only" | "vscode");
            let is_site = ["@generated/", "@site/", "@theme/"];
            let is_site = is_site.iter().any(|start| package.starts_with(start));
            is_known || is_site || package.contains(|sign: char| sign.is_ascii_uppercase())
        }
    }
}

/// Packages of Python whose only module has their name, among them many that no code imports. For
/// any other one that nothing imports nobody knows what it brings.
const SAME: &str = "\
    aiosqlite alembic anyio asyncpg bandit bcrypt black boto3 build celery certifi click colorama \
    coverage cryptography django fastapi filelock flake8 flask gevent greenlet gunicorn h11 h2 \
    hatchling hiredis httpcore httptools httpx hypercorn hypothesis idna isort itsdangerous jinja2 \
    jsonschema     markupsafe mkdocs mypy nox numpy orjson packaging pandas pathspec pluggy poetry pre-commit \
    psycopg pydantic pygments pylint pyright pytest pytz redis requests rich ruff scipy sniffio \
    sphinx sqlalchemy starlette tomli tomlkit torch tox tqdm traitlets twine typer tzdata urllib3 uv uvicorn \
    uvloop virtualenv websockets werkzeug wheel";

/// True when the lists say all that the package brings.
pub(super) fn has_known_modules(package: &str) -> bool {
    let name = plain(package);
    SAME.split_whitespace().any(|own| own == name) || modules_of(package).next().is_some()
}

/// True when the lists say which package brings a module of Python.
pub(super) fn has_known_package(path: &str) -> bool {
    let first = first_of(path);
    SAME.split_whitespace().any(|own| own == first) || pairs().any(|(module, _)| module == first)
}

/// The modules of a package of Python that have another name.
pub(super) fn modules_of(package: &str) -> impl Iterator<Item = &'static str> {
    let package = plain(package);
    pairs().filter_map(move |(module, own)| (own == package).then_some(module))
}

fn pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    let pairs = PYTHON.split_whitespace();
    pairs.filter_map(|pair| pair.split_once('='))
}

/// An import and the keys of all packages that surely bring it.
pub(super) struct Import<'p> {
    path: &'p str,
    wanted: Vec<String>,
}

impl<'p> Import<'p> {
    pub(super) fn new(family: Family, path: &'p str) -> Self {
        Self {
            path,
            wanted: wanted(family, path),
        }
    }
}

/// Names to look others up in, so that no name is held against each of the others: the packages of a
/// manifest or a lock, or what the imports of a project want.
pub(super) struct Names {
    family: Family,
    keys: BTreeSet<String>,
    alike: Alike,
}

impl Names {
    /// The names of packages. [`Self::fit_import`] asks them.
    pub(super) fn of_packages<'n>(family: Family, names: impl Iterator<Item = &'n str>) -> Self {
        let mut own = Self::new(family);
        for name in names {
            own.keys.insert(key(family, name));
            own.alike.add(family, name);
        }
        own
    }

    /// The names of imports, from [`package_of`]. [`Self::fit_package`] asks them.
    pub(super) fn of_imports<'n>(family: Family, paths: impl Iterator<Item = &'n str>) -> Self {
        let mut own = Self::new(family);
        for path in paths {
            own.keys.extend(wanted(family, path));
            own.alike.add(family, first_of(path));
        }
        own
    }

    fn new(family: Family) -> Self {
        Self {
            family,
            keys: BTreeSet::new(),
            alike: Alike::default(),
        }
    }

    pub(super) fn fit_import(&self, path: &str) -> Fit {
        self.fit(&Import::new(self.family, path))
    }

    /// As [`Self::fit_import`], for an import that many lists are asked about.
    pub(super) fn fit(&self, import: &Import<'_>) -> Fit {
        if import.wanted.iter().any(|key| self.keys.contains(key)) {
            Fit::Yes
        } else {
            self.alike(first_of(import.path))
        }
    }

    pub(super) fn fit_package(&self, name: &str) -> Fit {
        if self.keys.contains(&key(self.family, name)) {
            Fit::Yes
        } else {
            self.alike(name)
        }
    }

    fn alike(&self, name: &str) -> Fit {
        if self.family == Family::Python && self.alike.has(name) {
            Fit::Maybe
        } else {
            Fit::No
        }
    }
}

/// No package has a longer name, and the search for its parts takes the square of it.
const LONGEST: usize = 214;

/// Finds a name that is a part of another one or has it as a part.
#[derive(Default)]
struct Alike {
    words: BTreeSet<String>,
    /// All words, each on a line.
    text: String,
}

impl Alike {
    fn add(&mut self, family: Family, name: &str) {
        let word = squeezed(name);
        // Only in Python a package can bring a module of any name. Two letters are in every name.
        if family == Family::Python && word.len() > 2 && !self.words.contains(&word) {
            self.text.push_str(&word);
            self.text.push('\n');
            self.words.insert(word);
        }
    }

    fn has(&self, name: &str) -> bool {
        let word = squeezed(name);
        if word.len() > LONGEST {
            return true;
        }
        let mut parts = word.char_indices().flat_map(|(start, _)| {
            let ends = word[start..].char_indices().skip(1);
            let ends = ends.map(move |(end, _)| start + end);
            ends.chain([word.len()]).map(move |end| (start, end))
        });
        word.len() > 2
            && (self.text.contains(&word)
                || parts.any(|(start, end)| self.words.contains(&word[start..end])))
    }
}

/// The form of a package's name that [`wanted`] gives for an import of it.
fn key(family: Family, name: &str) -> String {
    match family {
        Family::Rust => name.replace('-', "_"),
        Family::Python => plain(name),
        Family::Script | Family::Go => name.to_owned(),
    }
}

/// The keys of all packages that surely bring an import.
fn wanted(family: Family, path: &str) -> Vec<String> {
    match family {
        Family::Rust => vec![path.to_owned()],
        // The types of `@a/b` are in `@types/a__b`.
        Family::Script => {
            let types = path.trim_start_matches('@').replace('/', "__");
            vec![path.to_owned(), format!("@types/{types}")]
        }
        Family::Go => starts(path, '/').map(str::to_owned).collect(),
        // `google.cloud.storage` is in `google-cloud-storage`, and `yaml` in `yaml` or `pyyaml`.
        Family::Python => {
            let listed = pairs().filter(|(module, _)| {
                let rest = path.strip_prefix(module);
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            });
            let listed = listed.map(|(_, package)| package.to_owned());
            starts(path, '.').map(plain).chain(listed).collect()
        }
    }
}

/// `a`, `a.b` and `a.b.c` for `a.b.c`.
fn starts(path: &str, sign: char) -> impl Iterator<Item = &str> {
    let ends = path.match_indices(sign).map(|(end, _)| end);
    ends.chain([path.len()]).map(|end| &path[..end])
}

fn first_of(path: &str) -> &str {
    path.split('.').next().unwrap_or(path)
}

/// One form for all ways to write a name
/// (<https://packaging.python.org/en/latest/specifications/name-normalization/>).
pub(super) fn plain(name: &str) -> String {
    let mut plain = String::with_capacity(name.len());
    for sign in name.chars() {
        if !matches!(sign, '-' | '_' | '.') {
            plain.extend(sign.to_lowercase());
        } else if !plain.ends_with('-') {
            plain.push('-');
        }
    }
    plain
}

fn squeezed(name: &str) -> String {
    let signs = name.chars().filter(|sign| sign.is_alphanumeric());
    signs.flat_map(char::to_lowercase).collect()
}
