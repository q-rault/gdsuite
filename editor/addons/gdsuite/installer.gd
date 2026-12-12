@tool
extends Node
## Gets the gdsuite the project's addon was made for: downloads its release
## from GitHub, checks it against the SHA-256 of download.cfg, and unpacks it
## in the editor's data folder, where every project finds it. Each version is
## downloaded once per computer. The addon of the Asset Store and of the
## GitHub releases ships download.cfg; the one `gdsuite init` installs gets
## it from the release of its version first.

## What it is doing, for the Problems dock.
signal progress(text: String)
## The program, or "" and why not.
signal finished(program: String, error: String)

const MANIFEST := "download.cfg"
## Where each release keeps its download.cfg.
const RELEASES := "https://github.com/q-rault/gdsuite/releases/download/v%s/"
## The release archive of each platform gdsuite is built for, by OS and
## Engine.get_architecture_name(). Windows on Arm runs the x86_64 build.
const TARGETS := {
	"Linux:x86_64": "x86_64-unknown-linux-musl",
	"Linux:arm64": "aarch64-unknown-linux-musl",
	"Windows:x86_64": "x86_64-pc-windows-msvc",
	"Windows:arm64": "x86_64-pc-windows-msvc",
	"macOS:x86_64": "x86_64-apple-darwin",
	"macOS:arm64": "aarch64-apple-darwin",
}
const CHUNK := 1 << 20
const TAR_BLOCK := 512

var _http: HTTPRequest
var _timer: Timer
var _release := {}
var _archive := ""
## Whether the download under way is download.cfg, before the program.
var _getting_manifest := false
## The version being downloaded, when not the project's.
var _version := ""


## The version of gdsuite the project's addon was made for, from its
## plugin.cfg: the version the team committed. "" when unreadable.
func wanted_version() -> String:
	var config := ConfigFile.new()
	if config.load(get_script().resource_path.get_base_dir().path_join("plugin.cfg")) != OK:
		return ""
	return str(config.get_value("plugin", "version", ""))


## The release of `version` (by default `wanted_version`) for this computer:
## {version, url, file, sha256, size}. Only {version} while its download.cfg
## is not on this computer yet; {version, error} when it cannot be downloaded.
func release(version := "") -> Dictionary:
	if version == "":
		version = wanted_version()
	var platform := "%s:%s" % [OS.get_name(), Engine.get_architecture_name()]
	var target: String = TARGETS.get(platform, "")
	if version == "" or target == "":
		var error := "gdsuite has no download for %s" % platform.replace(":", " ")
		return { "version": version, "error": error }
	var config := _manifest(version)
	if config == null:
		return { "version": version }
	if not config.has_section(target):
		var error := "gdsuite %s has no download for %s" % [version, platform.replace(":", " ")]
		return { "version": version, "error": error }
	return {
		"version": version,
		"url": str(config.get_value("release", "url", RELEASES % version)),
		"file": str(config.get_value(target, "file", "")),
		"sha256": str(config.get_value(target, "sha256", "")).to_lower(),
		"size": int(config.get_value(target, "size", 0)),
	}


## The download.cfg of `version`: the addon's, or the one fetched from its
## release before. null when neither is there.
func _manifest(version: String) -> ConfigFile:
	for path: String in [
		get_script().resource_path.get_base_dir().path_join(MANIFEST),
		_manifest_path(version),
	]:
		var config := ConfigFile.new()
		if config.load(path) == OK and str(config.get_value("release", "version", "")) == version:
			return config
	return null


static func _manifest_path(version: String) -> String:
	return program_path(version).get_base_dir().path_join(MANIFEST)


## Whether the program can be downloaded for this computer.
func can_download() -> bool:
	return not release().has("error")


## Where the program of `version` goes: shared by every project on this
## computer, so each version is downloaded once.
static func program_path(version: String) -> String:
	var data := EditorInterface.get_editor_paths().get_data_dir()
	var name := "gdsuite.exe" if OS.get_name() == "Windows" else "gdsuite"
	return data.path_join("gdsuite").path_join(version).path_join(name)


## The program of `wanted_version`, when downloaded before; or "".
func downloaded_program() -> String:
	var version := wanted_version()
	if version == "":
		return ""
	var path := program_path(version)
	return path if FileAccess.file_exists(path) else ""


func is_downloading() -> bool:
	return _http != null


## Downloads the release of `version` (by default the project's), then
## reports with `finished`.
func download(version := "") -> void:
	if is_downloading():
		return
	_version = version
	_release = release(version)
	if _release.has("error"):
		finished.emit("", _release.error)
		return
	var folder := program_path(_release.version).get_base_dir()
	DirAccess.make_dir_recursive_absolute(folder)
	_getting_manifest = not _release.has("sha256")
	if _getting_manifest:
		_archive = _manifest_path(_release.version) + ".part"
		_start_request(RELEASES % _release.version + MANIFEST)
	else:
		_archive = folder.path_join(_release.file + ".part")
		_start_request(_release.url + _release.file)


func _start_request(url: String) -> void:
	_http = HTTPRequest.new()
	_http.download_file = _archive
	_http.use_threads = true
	_http.max_redirects = 8
	_http.timeout = 120.0
	_use_proxy(_http)
	_http.request_completed.connect(_on_downloaded)
	add_child(_http)
	var error := _http.request(url)
	if error != OK:
		_fail("could not start the download (%s)" % error_string(error))
		return
	_timer = Timer.new()
	_timer.wait_time = 0.25
	_timer.timeout.connect(_show_progress)
	add_child(_timer)
	_timer.start()
	_show_progress()


func cancel() -> void:
	if is_downloading():
		_http.cancel_request()
		_fail("download cancelled")


func _show_progress() -> void:
	if _http == null or _getting_manifest:
		return
	var total := maxi(int(_release.size), _http.get_body_size())
	var done := _http.get_downloaded_bytes()
	progress.emit("Downloading gdsuite %s… %s of %s" % [_release.version, mb(done), mb(total)])


func _on_downloaded(result: int, code: int, _headers: PackedStringArray, _body: Variant) -> void:
	if result != HTTPRequest.RESULT_SUCCESS:
		_fail("the download failed (%s)" % _result_text(result))
		return
	if code != 200:
		_fail("the download failed: GitHub answered HTTP %d" % code)
		return
	if _getting_manifest:
		_got_manifest()
		return
	progress.emit("Checking gdsuite %s…" % _release.version)
	var sha256 := file_sha256(_archive)
	if sha256 != _release.sha256:
		_fail(
			(
				"the download is not the file this addon expects (SHA-256 %s instead of %s),"
				+ " so it was not used"
			)
			% [sha256, _release.sha256]
		)
		return
	var program := program_path(_release.version)
	var error := unpack(_archive, program)
	if error != "":
		_fail(error)
		return
	var output := []
	if OS.execute(program, PackedStringArray(["--version"]), output) != 0:
		_fail("the downloaded gdsuite does not start: " + "".join(output).strip_edges())
		return
	_done(program, "")


## Keeps the download.cfg of the release, then downloads the program.
func _got_manifest() -> void:
	var path := _manifest_path(_release.version)
	DirAccess.rename_absolute(_archive, path)
	_archive = ""
	_http.queue_free()
	_http = null
	if _timer != null:
		_timer.queue_free()
		_timer = null
	_release = release(_version)
	if not _release.has("sha256"):
		DirAccess.remove_absolute(path)
		var missing := "the release of gdsuite %s has no download.cfg" % _release.version
		_fail(_release.get("error", missing))
		return
	_getting_manifest = false
	_archive = program_path(_release.version).get_base_dir().path_join(_release.file + ".part")
	_start_request(_release.url + _release.file)


func _fail(error: String) -> void:
	_done("", error)


func _done(program: String, error: String) -> void:
	if _http != null:
		_http.queue_free()
		_http = null
	if _timer != null:
		_timer.queue_free()
		_timer = null
	if _archive != "":
		DirAccess.remove_absolute(_archive)
		_archive = ""
	finished.emit(program, error)


## Downloads through the proxy of HTTPS_PROXY, as curl and cargo do.
static func _use_proxy(http: HTTPRequest) -> void:
	var proxy := OS.get_environment("HTTPS_PROXY")
	if proxy == "":
		proxy = OS.get_environment("https_proxy")
	if proxy == "":
		return
	var address := proxy.get_slice("://", 1) if proxy.contains("://") else proxy
	address = address.get_slice("/", 0)
	# Without the user and password: Godot's proxy takes none.
	address = address.get_slice("@", address.count("@"))
	var host := address.get_slice(":", 0)
	var port := int(address.get_slice(":", 1)) if address.contains(":") else 80
	if host != "":
		http.set_https_proxy(host, port)


## The SHA-256 of the file at `path`, in lowercase hex; "" when unreadable.
static func file_sha256(path: String) -> String:
	var file := FileAccess.open(path, FileAccess.READ)
	if file == null:
		return ""
	var context := HashingContext.new()
	context.start(HashingContext.HASH_SHA256)
	while file.get_position() < file.get_length():
		context.update(file.get_buffer(CHUNK))
	return context.finish().hex_encode()


## Writes the gdsuite program of the release archive at `archive` (.tar.gz
## or .zip) to `program`, ready to run. Returns why not, or "".
static func unpack(archive: String, program: String) -> String:
	var name := program.get_file()
	var bytes := PackedByteArray()
	if archive.get_file().trim_suffix(".part").ends_with(".zip"):
		var zip := ZIPReader.new()
		if zip.open(archive) != OK:
			return "the download is not a zip archive"
		if zip.file_exists(name):
			bytes = zip.read_file(name)
		zip.close()
	else:
		var gzip := FileAccess.get_file_as_bytes(archive)
		bytes = tar_entry(gzip.decompress_dynamic(-1, FileAccess.COMPRESSION_GZIP), name)
	if bytes.is_empty():
		return "the download has no %s in it" % name
	# Written aside, then moved: a program cut short never counts as one.
	var partial := program + ".part"
	var file := FileAccess.open(partial, FileAccess.WRITE)
	if file == null:
		return "could not write %s (%s)" % [partial, error_string(FileAccess.get_open_error())]
	file.store_buffer(bytes)
	file.close()
	if OS.get_name() != "Windows":
		FileAccess.set_unix_permissions(
			partial,
			(
				FileAccess.UNIX_READ_OWNER
				| FileAccess.UNIX_WRITE_OWNER
				| FileAccess.UNIX_EXECUTE_OWNER
				| FileAccess.UNIX_READ_GROUP
				| FileAccess.UNIX_EXECUTE_GROUP
				| FileAccess.UNIX_READ_OTHER
				| FileAccess.UNIX_EXECUTE_OTHER
			)
		)
	if FileAccess.file_exists(program):
		DirAccess.remove_absolute(program)
	var error := DirAccess.rename_absolute(partial, program)
	if error != OK:
		return "could not write %s (%s)" % [program, error_string(error)]
	return ""


## The contents of the file named `name` in the tar archive `tar`, at any
## depth; empty when it has none.
static func tar_entry(tar: PackedByteArray, name: String) -> PackedByteArray:
	var offset := 0
	while offset + TAR_BLOCK <= tar.size():
		var header := tar.slice(offset, offset + TAR_BLOCK)
		var path := header.slice(0, 100).get_string_from_utf8()
		if path == "":
			break
		var size := _octal(header.slice(124, 136))
		var kind := header[156]
		var start := offset + TAR_BLOCK
		# A regular file: "0", or NUL in old archives.
		if (kind == 48 or kind == 0) and path.get_file() == name:
			return tar.slice(start, start + size)
		offset = start + ceili(size / float(TAR_BLOCK)) * TAR_BLOCK
	return PackedByteArray()


static func _octal(field: PackedByteArray) -> int:
	var value := 0
	for byte in field:
		if byte < 48 or byte > 55:
			if value > 0:
				break
			continue
		value = value * 8 + byte - 48
	return value


static func mb(bytes: int) -> String:
	return "%.1f MB" % (bytes / 1048576.0)


static func _result_text(result: int) -> String:
	match result:
		HTTPRequest.RESULT_CANT_CONNECT, HTTPRequest.RESULT_CANT_RESOLVE:
			return "could not reach github.com"
		HTTPRequest.RESULT_TLS_HANDSHAKE_ERROR:
			return "the secure connection failed"
		HTTPRequest.RESULT_TIMEOUT:
			return "it timed out"
		HTTPRequest.RESULT_DOWNLOAD_FILE_CANT_OPEN, HTTPRequest.RESULT_DOWNLOAD_FILE_WRITE_ERROR:
			return "could not write the file"
		HTTPRequest.RESULT_REDIRECT_LIMIT_REACHED:
			return "too many redirects"
	return "error %d" % result
