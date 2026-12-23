extends CanvasLayer
## Shows what the drive reports. No game logic here.

const HELP_SECONDS := 14.0
const CHOSEN := Color(1.0, 0.82, 0.35)
const PLAIN := Color(0.88, 0.90, 0.92)

@onready var world: DriveWorld = $"../World"
@onready var drive: Control = $Drive
@onready var car: Label = $Drive/Rows/Car
@onready var speed: Label = $Drive/Rows/Line/Speed
@onready var gear: Label = $Drive/Rows/Line/Gear
@onready var rpm: ProgressBar = $Drive/Rows/Rpm
@onready var info: Label = $Info/Text
@onready var help: Control = $Help
@onready var help_text: Label = $Help/Text
@onready var message: Label = $Bottom/Message
@onready var prompt: Control = $Bottom/Prompt
@onready var prompt_text: Label = $Bottom/Prompt/Text
@onready var dot: Control = $Dot
@onready var menu: Control = $Menu
@onready var menu_rows: VBoxContainer = $Menu/Rows
@onready var dark: ColorRect = $Dark
@onready var night: Control = $Night
@onready var clock: Label = $Night/Clock
@onready var caption: Label = $Night/Caption

var _shown_for := 0.0
var _mode := ""


func _ready() -> void:
	visible = false


func _process(delta: float) -> void:
	visible = world.has_begun() and not world.hides_hud()
	if world.has_begun() and Input.is_action_just_pressed("show_help"):
		_shown_for = HELP_SECONDS
		help.visible = not help.visible
	if not visible:
		return
	var v := world.hud()
	if v.mode != _mode:
		# Other buttons count now, so name them again for a while.
		if v.mode == "foot" and _mode == "car":
			_shown_for = 0.0
			help.visible = true
		_mode = v.mode
	if _shown_for < HELP_SECONDS:
		_shown_for += delta
		if _shown_for >= HELP_SECONDS:
			help.visible = false
	if help.visible:
		help_text.text = world.help_text()
	var film: bool = v.mode == "film"
	drive.visible = v.mode == "car"
	$Info.visible = not film
	$Help.modulate.a = 0.0 if film else 1.0
	dot.visible = v.mode == "foot" and v.menu_title == ""
	car.text = v.car
	car.visible = help.visible
	speed.text = "%d" % roundi(v.speed_kmh)
	gear.text = v.gear
	rpm.value = v.rpm
	if not film:
		info.text = "\n".join(_facts(v))
	message.text = "" if film else v.message
	prompt.visible = v.prompt != ""
	prompt_text.text = v.prompt
	_show_menu(v)
	dark.color.a = v.dark
	dark.visible = v.dark > 0.0
	night.visible = film
	if film:
		clock.text = _clock(v.hour)
		caption.text = v.caption


func _clock(hour: float) -> String:
	return "%02d.%02d" % [int(hour), int(fmod(hour, 1.0) * 60.0)]


func _facts(v: Dictionary) -> PackedStringArray:
	var lines := PackedStringArray([
		"Hari ke-%d, %s  |  %s" % [v.day, _clock(v.hour), v.weather],
		"Solar %d dari %d liter  |  lampu: %s" % [roundi(v.fuel_l), roundi(v.tank_l), v.lights],
	])
	if v.nearby != "":
		lines.append(v.nearby)
	lines.append("%s  |  %.5f, %.5f  |  %.0f m dpl" % [v.prayer, v.latitude, v.longitude, v.altitude])
	lines.append("%d fps  |  grafis: %s  |  %d chunk" % [Engine.get_frames_per_second(), v.quality, v.chunks])
	if v.synthetic:
		lines.append("Peta buatan, bukan tempat asli")
	return lines


func _show_menu(v: Dictionary) -> void:
	menu.visible = v.menu_title != ""
	if not menu.visible:
		return
	var items: PackedStringArray = v.menu_items
	while menu_rows.get_child_count() < items.size() + 1:
		var row := Label.new()
		row.add_theme_font_size_override("font_size", 24)
		menu_rows.add_child(row)
	for i in menu_rows.get_child_count():
		var row: Label = menu_rows.get_child(i)
		row.visible = i <= items.size()
		if i == 0:
			row.text = v.menu_title
			row.add_theme_color_override("font_color", Color(0.65, 0.72, 0.78))
		elif row.visible:
			var chosen: bool = i - 1 == v.menu_selected
			row.text = ("›  " if chosen else "    ") + items[i - 1]
			row.add_theme_color_override("font_color", CHOSEN if chosen else PLAIN)
	menu.reset_size()
