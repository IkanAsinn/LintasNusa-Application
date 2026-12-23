extends PanelContainer
## The menu: a batik band with the title, rows with a sliding highlight, and
## the buttons that work here.

const Kit := preload("res://scripts/ui_kit.gd")
const BATIK := preload("res://shaders/batik.gdshader")
const HEADER := 78.0
const TEXT_SIZE := 23

var _title := Kit.label("", 32, Kit.CREAM, Kit.bold(0.0))
var _subtitle := Kit.label("", 18, Color(1.0, 0.95, 0.86, 0.85))
var _header := ColorRect.new()
var _list := Control.new()
var _hints := HBoxContainer.new()
var _bold := Kit.bold()
var _items := PackedStringArray()
var _swatches := PackedColorArray()
var _selected := 0
var _at := 0.0
var _row := 46.0
var _nudge := 0.0
var _shown := ""
var _hint_text := ""
var _tween: Tween


func _ready() -> void:
	var box := Kit.card(Kit.GOLD, SIDE_BOTTOM, 0.0)
	box.corner_radius_top_left = 18
	box.corner_radius_top_right = 4
	box.shadow_size = 28
	box.content_margin_left = 0.0
	box.content_margin_bottom = 5.0
	add_theme_stylebox_override("panel", box)
	var rows := VBoxContainer.new()
	rows.add_theme_constant_override("separation", 0)
	add_child(rows)

	_header.custom_minimum_size.y = HEADER
	var batik := ShaderMaterial.new()
	batik.shader = BATIK
	batik.set_shader_parameter("slant", 0.35)
	_header.material = batik
	_header.resized.connect(func() -> void: batik.set_shader_parameter("size", _header.size))
	rows.add_child(_header)
	var words := VBoxContainer.new()
	words.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	words.offset_left = 28.0
	words.alignment = BoxContainer.ALIGNMENT_CENTER
	words.add_theme_constant_override("separation", -4)
	_title.add_theme_color_override("font_shadow_color", Color(0.25, 0.04, 0.02, 0.6))
	_title.add_theme_constant_override("shadow_offset_y", 2)
	words.add_child(_title)
	words.add_child(_subtitle)
	_header.add_child(words)

	_list.draw.connect(_draw_list)
	rows.add_child(_list)

	var foot := MarginContainer.new()
	foot.add_theme_constant_override("margin_left", 28)
	foot.add_theme_constant_override("margin_right", 28)
	foot.add_theme_constant_override("margin_top", 6)
	foot.add_theme_constant_override("margin_bottom", 14)
	_hints.add_theme_constant_override("separation", 22)
	foot.add_child(_hints)
	rows.add_child(foot)
	visible = false


func show_menu(v: Dictionary, delta: float) -> void:
	if v.menu_title == "":
		visible = false
		_shown = ""
		return
	var garage: bool = v.mode == "garage"
	if v.menu_title != _shown:
		_shown = v.menu_title
		var parts := _shown.trim_suffix(")").split(" (", true, 1)
		_title.text = parts[0]
		_subtitle.text = parts[1] if parts.size() > 1 else ""
		_subtitle.visible = parts.size() > 1
		_at = v.menu_selected
		_appear()
	if v.menu_hints != _hint_text:
		_hint_text = v.menu_hints
		Kit.clear(_hints)
		for line in _hint_text.split("\n"):
			_hints.add_child(Kit.hint(line, 15, Kit.SOFT))
	if garage and v.menu_items != _items and _items.size() == v.menu_items.size():
		_nudge = 1.0
	_nudge = move_toward(_nudge, 0.0, delta * 5.0)
	_items = v.menu_items
	_swatches = v.menu_swatches
	_selected = v.menu_selected
	_at = lerpf(_at, _selected, 1.0 - exp(-22.0 * delta))
	_row = 41.0 if garage else 52.0
	var wide := 600.0 if garage else 480.0
	for item in _items:
		if not item.contains("‹"):
			wide = maxf(wide, _bold.get_string_size(item, HORIZONTAL_ALIGNMENT_LEFT, -1, TEXT_SIZE).x + 110.0)
	_list.custom_minimum_size = Vector2(wide, _items.size() * _row + 24.0)
	_list.queue_redraw()
	visible = true
	reset_size()
	# In the garage the list leaves room for the car.
	var screen := get_viewport().get_visible_rect().size
	position = (screen * Vector2(0.5, 0.5) - size / 2.0) if not garage else Vector2(56.0, (screen.y - size.y) / 2.0)


func _appear() -> void:
	if _tween:
		_tween.kill()
	modulate.a = 0.0
	_header.modulate.a = 0.0
	_tween = create_tween().set_parallel()
	_tween.tween_property(self, "modulate:a", 1.0, 0.16)
	_tween.tween_property(_header, "modulate:a", 1.0, 0.35)


func _draw_list() -> void:
	var font := ThemeDB.fallback_font
	var wide := _list.size.x
	var top := 12.0
	var y := top + _at * _row
	var lean := 10.0
	var bar := PackedVector2Array([
		Vector2(14.0 + lean, y + 2.0), Vector2(wide - 14.0, y + 2.0),
		Vector2(wide - 14.0 - lean, y + _row - 2.0), Vector2(14.0, y + _row - 2.0)])
	var warm := Color(1.0, 0.60, 0.16)
	_list.draw_polygon(bar, PackedColorArray([Kit.GOLD, warm, warm, Kit.GOLD]))
	for i in _items.size():
		var line := top + i * _row
		var middle := line + _row / 2.0
		var on := i == _selected
		var ink := Kit.INK if on else Kit.CREAM
		var base := middle + TEXT_SIZE * 0.36
		if i > 0:
			_list.draw_line(Vector2(34.0, line), Vector2(wide - 34.0, line), Color(1, 1, 1, 0.05), 1.0)
		var parts := _items[i].split(":  ‹ ", true, 1)
		var face: Font = _bold if on or parts.size() == 1 else font
		# A long name needs the place of its label.
		if parts.size() == 2:
			var room := _bold.get_string_size(parts[1] + "      ", HORIZONTAL_ALIGNMENT_LEFT, -1, TEXT_SIZE).x
			if font.get_string_size(parts[0], HORIZONTAL_ALIGNMENT_LEFT, -1, TEXT_SIZE).x + room > wide - 100.0:
				parts[0] = ""
		_list.draw_string(face, Vector2(38.0, base), parts[0], HORIZONTAL_ALIGNMENT_LEFT, -1, TEXT_SIZE, ink if on or parts.size() == 1 else Kit.SOFT)
		if parts.size() == 1:
			if on:
				_triangle(Vector2(wide - 44.0, middle), 1.0, ink)
			continue
		var value := parts[1].trim_suffix(" ›")
		var right := wide - 62.0
		var long := _bold.get_string_size(value, HORIZONTAL_ALIGNMENT_LEFT, -1, TEXT_SIZE).x
		_list.draw_string(_bold, Vector2(right - long, base), value, HORIZONTAL_ALIGNMENT_LEFT, -1, TEXT_SIZE, ink)
		var start := right - long
		if i < _swatches.size() and _swatches[i].a > 0.0:
			start -= 24.0
			_list.draw_circle(Vector2(start + 4.0, middle), 11.0, ink, true, -1.0, true)
			_list.draw_circle(Vector2(start + 4.0, middle), 9.0, _swatches[i], true, -1.0, true)
			start -= 10.0
		if on:
			_triangle(Vector2(right + 20.0 + 4.0 * _nudge, middle), 1.0, ink)
			_triangle(Vector2(start - 20.0 - 4.0 * _nudge, middle), -1.0, ink)


func _triangle(at: Vector2, way: float, color: Color) -> void:
	_list.draw_colored_polygon(PackedVector2Array([
		at + Vector2(-5.0 * way, -8.0), at + Vector2(7.0 * way, 0.0), at + Vector2(-5.0 * way, 8.0)]), color)
