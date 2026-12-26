# Writes the licence of Godot and of everything inside it to the file after "--".
extends SceneTree

func _init() -> void:
	var out := FileAccess.open(OS.get_cmdline_user_args()[0], FileAccess.WRITE)
	out.store_line("Godot Engine, https://godotengine.org/license\n")
	out.store_line(Engine.get_license_text())
	out.store_line("Parts of Godot by others:\n")
	for component in Engine.get_copyright_info():
		out.store_line(component["name"])
		for part in component["parts"]:
			for owner in part["copyright"]:
				out.store_line("  (c) " + owner)
			out.store_line("  License: " + part["license"])
	var texts := Engine.get_license_info()
	for title in texts:
		out.store_line("\n--- " + title + " ---\n")
		out.store_line(texts[title])
	out.close()
	quit()
