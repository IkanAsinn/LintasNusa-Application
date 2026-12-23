extends CanvasLayer
## Shows what the drive reports. No game logic here.

const HELP_SECONDS := 14.0

@onready var world: DriveWorld = $"../World"
@onready var speed: Label = $Drive/Rows/Line/Speed
@onready var gear: Label = $Drive/Rows/Line/Gear
@onready var rpm: ProgressBar = $Drive/Rows/Rpm
@onready var info: Label = $Info/Text
@onready var help: Control = $Help
@onready var help_text: Label = $Help/Text

var _shown_for := 0.0


func _ready() -> void:
	visible = false


func _process(delta: float) -> void:
	visible = world.has_begun() and not world.hides_hud()
	if world.has_begun() and Input.is_action_just_pressed("show_help"):
		_shown_for = HELP_SECONDS
		help.visible = not help.visible
	if not visible:
		return
	if _shown_for < HELP_SECONDS:
		_shown_for += delta
		if _shown_for >= HELP_SECONDS:
			help.visible = false
	if help.visible:
		help_text.text = world.help_text()
	var v := world.hud()
	speed.text = "%d" % roundi(v.speed_kmh)
	gear.text = v.gear
	rpm.value = v.rpm
	var lines := PackedStringArray([
		"%d fps" % Engine.get_frames_per_second(),
		"%.5f, %.5f  |  %.0f m dpl" % [v.latitude, v.longitude, v.altitude],
		"%02d.%02d  |  %s" % [int(v.hour), int(fmod(v.hour, 1.0) * 60.0), v.weather],
		"%d chunk dimuat  |  grafis: %s  |  lampu: %s" % [v.chunks, v.quality, v.lights],
	])
	if v.synthetic:
		lines.append("Peta buatan, bukan tempat asli")
	info.text = "\n".join(lines)

