//! The `Standard` type.

use std::collections::HashSet;
use std::sync::LazyLock;

/// `sys.stdlib_module_names` of Python 3.13 and 3.14, with the modules that left since 3.8.
const PYTHON: &str = "__future__ __main__ _abc _aix_support _android_support _apple_support _ast _asyncio \
    _bisect _blake2 _bz2 _codecs _codecs_cn _codecs_hk _codecs_iso2022 _codecs_jp _codecs_kr \
    _codecs_tw _collections _collections_abc _colorize _compat_pickle _compression \
    _contextvars _csv _ctypes _curses _curses_panel _datetime _dbm _decimal _elementtree \
    _frozen_importlib _frozen_importlib_external _functools _gdbm _hashlib _heapq _imp \
    _interpchannels _interpqueues _interpreters _io _ios_support _json _locale _lsprof _lzma \
    _markupbase _md5 _multibytecodec _multiprocessing _opcode _opcode_metadata _operator \
    _osx_support _overlapped _pickle _posixshmem _posixsubprocess _py_abc _pydatetime \
    _pydecimal _pyio _pylong _pyrepl _queue _random _scproxy _sha1 _sha2 _sha3 _signal \
    _sitebuiltins _socket _sqlite3 _sre _ssl _stat _statistics _string _strptime _struct \
    _suggestions _symtable _sysconfig _thread _threading_local _tkinter _tokenize _tracemalloc \
    _typeshed _typing _uuid _warnings _weakref _weakrefset _winapi _wmi _zoneinfo abc aifc \
    annotationlib antigravity argparse array ast asynchat asyncio asyncore atexit audioop \
    base64 bdb binascii binhex bisect builtins bz2 cProfile calendar cgi cgitb chunk cmath cmd \
    code codecs codeop collections colorsys compileall compression concurrent configparser \
    contextlib contextvars copy copyreg crypt csv ctypes curses dataclasses datetime dbm \
    decimal difflib dis distutils doctest dummy_threading email encodings ensurepip enum errno \
    faulthandler fcntl filecmp fileinput fnmatch formatter fractions ftplib functools gc \
    genericpath getopt getpass gettext glob graphlib grp gzip hashlib heapq hmac html http \
    idlelib imaplib imghdr imp importlib inspect io ipaddress itertools json keyword lib2to3 \
    linecache locale logging lzma macpath mailbox mailcap marshal math mimetypes mmap \
    modulefinder msilib msvcrt multiprocessing netrc nis nntplib nt ntpath nturl2path numbers \
    opcode operator optparse os ossaudiodev parser pathlib pdb pickle pickletools pipes \
    pkgutil platform plistlib poplib posix posixpath pprint profile pstats pty pwd py_compile \
    pyclbr pydoc pydoc_data pyexpat queue quopri random re readline reprlib resource \
    rlcompleter runpy sched secrets select selectors shelve shlex shutil signal site smtpd \
    smtplib sndhdr socket socketserver spwd sqlite3 sre_compile sre_constants sre_parse ssl \
    stat statistics string stringprep struct subprocess sunau symbol symtable sys sysconfig \
    syslog tabnanny tarfile telnetlib tempfile termios textwrap this threading time timeit \
    tkinter token tokenize tomllib trace traceback tracemalloc tty turtle turtledemo types \
    typing unicodedata unittest urllib uu uuid venv warnings wave weakref webbrowser winreg \
    winsound wsgiref xdrlib xml xmlrpc zipapp zipfile zipimport zlib zoneinfo";

/// Node's `module.builtinModules`, without the parts after a slash.
const NODE: &str = "assert async_hooks buffer child_process cluster console constants crypto dgram \
    diagnostics_channel dns domain events fs http http2 https inspector module net os path \
    perf_hooks process punycode querystring readline repl stream string_decoder sys timers tls \
    trace_events tty url util v8 vm wasi worker_threads zlib";

/// The first folders of Go's `src` that a program can import, and `C` for the code of cgo.
const GO: &str = "C archive bufio builtin bytes cmp compress container context crypto database debug embed \
    encoding errors expvar flag fmt go hash html image index io iter log maps math mime net os \
    path plugin reflect regexp runtime simd slices sort strconv strings structs sync syscall \
    testing text time unicode unique unsafe uuid weak";

/// Names that a language brings along: the first part of an import.
pub(crate) struct Standard {
    pub(crate) python: HashSet<&'static str>,
    /// Without `node:` before it.
    pub(crate) node: HashSet<&'static str>,
    pub(super) go: HashSet<&'static str>,
}

/// The sets, made at the first use.
pub(crate) static STANDARD: LazyLock<Standard> = LazyLock::new(|| Standard {
    python: set(PYTHON),
    node: set(NODE),
    go: set(GO),
});

fn set(names: &'static str) -> HashSet<&'static str> {
    names.split_whitespace().collect()
}
