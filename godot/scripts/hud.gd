extends CanvasLayer
## Shows what the drive reports. No game logic here.

const HELP_SECONDS := 14.0
const Kit := preload("res://scripts/ui_kit.gd")
const PlaceName := preload("res://scripts/place_name.gd")

@onready var world: DriveWorld = $"../World"
@onready var drive: Control = $Drive
@onready var car: Label = $Drive/Rows/Car
@onready var speed: Label = $Drive/Rows/Line/Speed
@onready var gear: Label = $Drive/Rows/Line/Gear
@onready var rpm: ProgressBar = $Drive/Rows/Rpm
@onready var map: Control = $Map
@onready var map_lines: Control = $Map/Lines
@onready var fuel: ProgressBar = $Fuel
@onready var info: VBoxContainer = $Info/Rows
@onready var help: Control = $Help
@onready var help_rows: VBoxContainer = $Help/Rows
@onready var message: PanelContainer = $Bottom/Message
@onready var prompt: Control = $Bottom/Prompt
@onready var dot: Control = $Dot
@onready var menu: PanelContainer = $Menu
@onready var shade: ColorRect = $Shade
@onready var dark: ColorRect = $Dark
@onready var night: Control = $Night
@onready var clock: Label = $Night/Clock
@onready var caption: Label = $Night/Caption

var _shown_for := 0.0
var _mode := ""
var _help_text := ""
var _prompt_text := ""
var _time := Kit.label("", 40, Kit.GOLD, Kit.bold())
var _day := Kit.label("", 17, Kit.SOFT)
var _weather := Kit.label("", 20, Kit.CREAM, Kit.bold())
var _nearby := Kit.label("", 18, Kit.CREAM)
var _prayer := Kit.label("", 18, Kit.CREAM)
var _tank := Kit.label("", 18, Kit.CREAM)
var _place := Kit.label("", 15, Kit.SOFT)
var _machine := Kit.label("", 15, Kit.SOFT)
var _area := PlaceName.new()
var _made_up := Kit.label("", 15, Kit.GOLD)


## The window is closed, by its button or by the system.
func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_CLOSE_REQUEST:
		world.save_journey()


func _ready() -> void:
	visible = false
	shade.color.a = 0.0
	$Info.add_theme_stylebox_override("panel", Kit.card(Kit.GOLD, SIDE_LEFT, 14.0))
	$Help.add_theme_stylebox_override("panel", Kit.card(Kit.RED, SIDE_TOP, 14.0))
	prompt.add_theme_stylebox_override("panel", Kit.card(Kit.GOLD, SIDE_BOTTOM, 12.0))
	drive.add_theme_stylebox_override("panel", Kit.card(Kit.GOLD, SIDE_RIGHT, 14.0))
	Kit.bar(rpm, Color.WHITE)
	Kit.bar(fuel, Color.WHITE)
	speed.add_theme_font_override("font", Kit.bold(0.18))
	speed.add_theme_color_override("font_color", Kit.CREAM)
	car.add_theme_color_override("font_color", Kit.SOFT)
	$Drive/Rows/Line/Unit.add_theme_color_override("font_color", Kit.SOFT)
	var knob := StyleBoxFlat.new()
	knob.bg_color = Kit.GOLD
	knob.set_corner_radius_all(4)
	knob.corner_radius_bottom_right = 12
	gear.add_theme_stylebox_override("normal", knob)
	gear.add_theme_font_override("font", Kit.bold())
	gear.add_theme_color_override("font_color", Kit.INK)
	clock.add_theme_font_override("font", Kit.bold())
	clock.add_theme_color_override("font_color", Kit.GOLD)
	add_child(_area)
	move_child(_area, $Shade.get_index())
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 16)
	var beside := VBoxContainer.new()
	beside.alignment = BoxContainer.ALIGNMENT_CENTER
	beside.add_theme_constant_override("separation", -2)
	beside.add_child(_day)
	beside.add_child(_weather)
	top.add_child(_time)
	top.add_child(beside)
	for row: Control in [top, _nearby, _prayer, _tank, _place, _machine, _made_up]:
		info.add_child(row)


func _process(delta: float) -> void:
	visible = world.has_begun() and not world.hides_hud()
	# A photo shows no writing.
	offset.x = 0.0
	if world.has_begun() and Input.is_action_just_pressed("show_help"):
		_shown_for = HELP_SECONDS
		help.visible = not help.visible
	if not visible:
		return
	var v := world.hud()
	if v.mode != _mode:
		# Other buttons count now, so name them again for a while.
		if (v.mode == "foot" and _mode == "car") or v.mode == "photo":
			_shown_for = 0.0
			help.visible = true
		_mode = v.mode
	if _shown_for < HELP_SECONDS:
		_shown_for += delta
		if _shown_for >= HELP_SECONDS:
			help.visible = false
	if help.visible:
		_show_help(world.help_text())
	var film: bool = v.mode == "film"
	drive.visible = v.mode == "car"
	var garage: bool = v.mode in ["garage", "photo"]
	if v.shooting:
		offset.x = 100000.0
	$Info.visible = not film and not garage
	$Help.size = Vector2.ZERO
	$Help.position.x = get_viewport().get_visible_rect().size.x - $Help.size.x - 30.0
	$Help.modulate.a = 0.0 if film or v.mode == "garage" or v.map_big else 1.0
	map.visible = not film and not garage
	if map.visible:
		_lay_out_map(v.map_big)
		map_lines.show_map(world, v)
	fuel.visible = map.visible and not v.map_big
	fuel.value = v.fuel_l / v.tank_l
	fuel.self_modulate = Kit.TEAL if fuel.value > 0.15 else Kit.RED
	dot.visible = v.mode == "foot" and v.menu_title == ""
	car.text = v.car
	car.visible = help.visible
	speed.text = "%d" % roundi(v.speed_kmh)
	gear.text = v.gear
	rpm.max_value = v.max_rpm
	rpm.value = v.rpm
	rpm.self_modulate = Kit.TEAL.lerp(Kit.RED, smoothstep(0.55, 0.95, v.rpm / v.max_rpm))
	if not film:
		_show_facts(v)
	_area.show_area(v, not film and not garage and not v.map_big)
	message.say("" if film else v.message)
	_show_prompt(v)
	menu.show_menu(v, delta)
	# The world steps back behind a question, but not behind the paint shop.
	var wanted := 0.45 if menu.visible and v.mode != "garage" else 0.0
	shade.color.a = lerpf(shade.color.a, wanted, 1.0 - exp(-10.0 * delta))
	dark.color.a = v.dark
	dark.visible = v.dark > 0.0
	night.visible = film
	if film:
		clock.text = _clock(v.hour)
		caption.text = v.caption


func _clock(hour: float) -> String:
	return "%02d.%02d" % [int(hour), int(fmod(hour, 1.0) * 60.0)]


func _show_facts(v: Dictionary) -> void:
	_time.text = _clock(v.hour)
	_day.text = world.words("Hari ke-%d") % v.day
	_weather.text = v.weather
	_nearby.text = v.nearby.replace("  |  ", "   ")
	_nearby.visible = v.nearby != ""
	_prayer.text = v.prayer
	_tank.text = world.words("%s %d dari %d liter   Lampu %s") % [v.fuel.capitalize(), roundi(v.fuel_l), roundi(v.tank_l), v.lights]
	_place.text = world.words("%.5f, %.5f   %.0f m dpl") % [v.latitude, v.longitude, v.altitude]
	_machine.text = world.words("%d fps   Grafis %s   %d chunk") % [Engine.get_frames_per_second(), v.quality, v.chunks]
	_made_up.text = world.words("Peta buatan, bukan tempat asli")
	_made_up.visible = v.synthetic
	$Drive/Rows/Line/Unit.text = world.words("km/j")


func _show_help(text: String) -> void:
	if text == _help_text:
		return
	_help_text = text
	Kit.clear(help_rows)
	help_rows.add_child(Kit.label(world.words("Tombol"), 22, Kit.GOLD, Kit.bold()))
	for line in text.strip_edges().split("\n"):
		help_rows.add_child(Kit.hint(line, 15))


func _show_prompt(v: Dictionary) -> void:
	prompt.visible = v.prompt != ""
	if v.prompt == _prompt_text or not prompt.visible:
		return
	_prompt_text = v.prompt
	Kit.clear(prompt)
	if v.mode == "photo":
		prompt.add_child(Kit.label(v.prompt.replace("  |  ", "     "), 22, Kit.CREAM, Kit.bold()))
	else:
		prompt.add_child(Kit.hint(v.prompt, 22))


## The small map lies in the bottom left corner with the fuel below it.
func _lay_out_map(big: bool) -> void:
	var screen := get_viewport().get_visible_rect().size
	if big:
		map.size = Vector2.ONE * minf(screen.x, screen.y) * 0.8
		map.position = (screen - map.size) / 2.0
	else:
		map.size = Vector2(0.36, 0.24) * screen.y
		map.position = Vector2(30.0, screen.y - map.size.y - 48.0)
	map.self_modulate.a = 1.2 if big else 1.0
	fuel.position = map.position + Vector2(0.0, map.size.y + 6.0)
	fuel.size = Vector2(map.size.x, 8.0)
