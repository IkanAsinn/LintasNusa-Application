extends RefCounted
## Colours, cards and key caps shared by everything drawn over the game.

const INK := Color(0.055, 0.085, 0.135)
const CARD := Color(0.055, 0.085, 0.135, 0.93)
const LIFTED := Color(0.12, 0.17, 0.25)
const GOLD := Color(0.98, 0.70, 0.22)
const RED := Color(0.80, 0.20, 0.14)
const TEAL := Color(0.15, 0.72, 0.68)
const CREAM := Color(1.0, 0.95, 0.86)
const SOFT := Color(0.66, 0.73, 0.81)


static func bold(lean := 0.0) -> FontVariation:
	var font := FontVariation.new()
	font.base_font = ThemeDB.fallback_font
	font.variation_embolden = 0.75
	font.variation_transform = Transform2D(Vector2(1.0, lean), Vector2(0.0, 1.0), Vector2.ZERO)
	return font


## A dark card with a coloured edge on one side.
static func card(edge: Color = GOLD, side: Side = SIDE_LEFT, margin := 18.0) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = CARD
	box.set_corner_radius_all(4)
	box.corner_radius_bottom_right = 18
	box.set_border_width(side, 5)
	box.border_color = edge
	box.shadow_color = Color(0, 0, 0, 0.35)
	box.shadow_size = 12
	box.shadow_offset = Vector2(0, 5)
	box.set_content_margin_all(margin)
	box.content_margin_left = margin + 6.0
	return box


## The icon with the name of the game beside it, and a line under the name.
static func logo(height: float, line: Label) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_theme_constant_override("separation", roundi(height * 0.14))
	row.add_child(_drawing(preload("res://icon.svg"), height))
	var words := VBoxContainer.new()
	words.mouse_filter = Control.MOUSE_FILTER_IGNORE
	words.alignment = BoxContainer.ALIGNMENT_CENTER
	words.add_theme_constant_override("separation", 0)
	words.add_child(_drawing(preload("res://assets/logo/title.svg"), height * 0.68))
	words.add_child(line)
	row.add_child(words)
	return row


static func _drawing(texture: Texture2D, height: float) -> TextureRect:
	var made := TextureRect.new()
	made.texture = texture
	made.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	made.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	made.custom_minimum_size = Vector2(height * texture.get_width() / texture.get_height(), height)
	made.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	made.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return made


static func label(text := "", size := 20, color := CREAM, font: Font = null) -> Label:
	var made := Label.new()
	made.text = text
	made.mouse_filter = Control.MOUSE_FILTER_IGNORE
	made.add_theme_font_size_override("font_size", size)
	made.add_theme_color_override("font_color", color)
	if font:
		made.add_theme_font_override("font", font)
	return made


## A key or button as it looks on the keyboard.
static func cap(text: String, size := 17) -> Label:
	var made := label(text, size, INK, bold())
	var box := StyleBoxFlat.new()
	box.bg_color = CREAM
	box.border_color = Color(0.70, 0.62, 0.50)
	box.border_width_bottom = 4
	box.set_corner_radius_all(6)
	box.content_margin_left = 9.0
	box.content_margin_right = 9.0
	box.content_margin_top = 1.0
	box.content_margin_bottom = 5.0
	made.add_theme_stylebox_override("normal", box)
	made.custom_minimum_size.x = size * 1.9
	made.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	made.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return made


## "W, S  gas, rem" as key caps followed by what they do.
static func hint(line: String, size := 17, color := CREAM) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_theme_constant_override("separation", 6)
	var parts := line.split("  ", true, 1)
	if parts.size() == 2:
		for key in parts[0].split(", "):
			row.add_child(cap(key, size))
		var gap := Control.new()
		gap.custom_minimum_size.x = 4.0
		row.add_child(gap)
	row.add_child(label(parts[-1], size + 1, color if parts.size() == 2 else SOFT))
	return row


static func clear(box: Node) -> void:
	for child in box.get_children():
		box.remove_child(child)
		child.queue_free()


static func bar(progress: ProgressBar, fill: Color) -> void:
	var back := StyleBoxFlat.new()
	back.bg_color = Color(1, 1, 1, 0.12)
	back.skew = Vector2(0.5, 0.0)
	var front := StyleBoxFlat.new()
	front.bg_color = fill
	front.skew = Vector2(0.5, 0.0)
	progress.add_theme_stylebox_override("background", back)
	progress.add_theme_stylebox_override("fill", front)
