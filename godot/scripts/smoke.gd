extends Node3D
## Smallest scene that needs the Rust library. Used by the smoke test.


func _ready() -> void:
	print(BuildInfo.summary())
	if "--smoke" in OS.get_cmdline_user_args():
		get_tree().quit()
