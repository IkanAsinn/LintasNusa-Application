extends Control
## The road to the start: a line that fills up, and a small car at its end.

const Kit := preload("res://scripts/ui_kit.gd")
const CAR := [
	Vector2(-34, -7), Vector2(-33, -19), Vector2(-28, -31), Vector2(6, -31), Vector2(15, -20),
	Vector2(31, -17), Vector2(34, -13), Vector2(34, -6), Vector2(-34, -6)]
const GLASS := [
	[Vector2(-26, -28), Vector2(-14, -28), Vector2(-14, -20), Vector2(-29, -20)],
	[Vector2(-11, -28), Vector2(4, -28), Vector2(11, -20), Vector2(-11, -20)]]

## From 0 to 1; the car follows smoothly.
var share := 0.0
var _shown := 0.0
var _bold := Kit.bold()


func _process(delta: float) -> void:
	_shown = lerpf(_shown, share, 1.0 - exp(-5.0 * delta))
	if share >= 1.0 and _shown > 0.998:
		_shown = 1.0
	queue_redraw()


func _draw() -> void:
	var road := size.y - 30.0
	var from := 34.0
	var to := size.x - 130.0
	var x := lerpf(from, to, _shown)
	# Asphalt with a dashed line, painted gold as far as the car has come.
	draw_rect(Rect2(0.0, road, size.x - 96.0, 12.0), Color(0.05, 0.07, 0.11, 0.9))
	var dash := 10.0
	while dash < size.x - 110.0:
		draw_rect(Rect2(dash, road + 5.0, 18.0, 2.0), Color(1, 1, 1, 0.35))
		dash += 34.0
	draw_polygon(
		PackedVector2Array([Vector2(0, road), Vector2(x, road), Vector2(x, road + 12.0), Vector2(0, road + 12.0)]),
		PackedColorArray([Kit.RED, Kit.GOLD, Kit.GOLD, Kit.RED]))
	var bounce := sin(Time.get_ticks_msec() * 0.018) * 0.7 if _shown < 1.0 else 0.0
	_draw_car(Vector2(x, road + bounce))
	draw_string(_bold, Vector2(size.x - 84.0, road + 15.0), "%d%%" % roundi(_shown * 100.0),
		HORIZONTAL_ALIGNMENT_RIGHT, 84.0, 30, Kit.CREAM)


func _draw_car(at: Vector2) -> void:
	var lamp := at + Vector2(33.0, -13.0)
	draw_polygon(
		PackedVector2Array([lamp, lamp + Vector2(70, -8), lamp + Vector2(70, 14)]),
		PackedColorArray([Color(1, 0.93, 0.7, 0.55), Color(1, 0.93, 0.7, 0), Color(1, 0.93, 0.7, 0)]))
	var move := Transform2D(0.0, at)
	draw_colored_polygon(move * PackedVector2Array(CAR), Kit.CREAM)
	for pane: Array in GLASS:
		draw_colored_polygon(move * PackedVector2Array(pane), Kit.INK)
	draw_rect(Rect2(at + Vector2(-34, -12), Vector2(3, 5)), Kit.RED)
	var turn := at.x / 7.0
	for wheel: float in [-20.0, 20.0]:
		var hub := at + Vector2(wheel, -6.0)
		draw_circle(hub, 8.0, Color(0.04, 0.05, 0.07), true, -1.0, true)
		draw_circle(hub, 4.2, Kit.GOLD, true, -1.0, true)
		var spoke := Vector2.from_angle(turn) * 4.0
		draw_line(hub - spoke, hub + spoke, Kit.INK, 1.5, true)
