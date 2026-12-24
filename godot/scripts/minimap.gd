extends Control
## Draws the roads and stops around the player. The lines come from the drive;
## x is east and y is south, in metres.

const ROAD := Color(0.93, 0.93, 0.90)
const EDGE := Color(0.10, 0.13, 0.15, 0.85)
const ME := Color(1.0, 0.78, 0.22)
const STOPS := {
	"S": Color(0.10, 0.62, 0.62),
	"M": Color(0.20, 0.62, 0.28),
	"T": Color(0.25, 0.48, 0.90),
	"F": Color(0.10, 0.22, 0.46),
}

var _version := -1
var _roads: Array = []
var _stops: Array = []
var _at := Vector2.ZERO
var _yaw := 0.0
var _car := Vector2.ZERO
var _car_yaw := 0.0
var _on_foot := false
var _big := false
var _scale := 0.4
var _north := "U"
var _legend: Array = []


func show_map(world: DriveWorld, v: Dictionary) -> void:
	if v.map_version != _version:
		_version = v.map_version
		var lines := world.map_lines()
		_roads = lines.roads
		_stops = lines.stops
		# Close together from afar: the filling station lies on top.
		_stops.reverse()
	_north = world.words("U")
	_legend = [["S", world.words("SPBU")], ["M", world.words("Musholla")], ["T", world.words("Toilet")], ["F", world.words("Pelabuhan")]]
	_at = v.map_at
	_yaw = v.map_yaw
	_car = v.map_car
	_car_yaw = v.map_car_yaw
	_on_foot = v.mode == "foot"
	_big = v.map_big
	# Farther ahead at speed, and close enough to find the car on foot.
	var reach := 3000.0 if _big else (90.0 if _on_foot else 260.0 + minf(v.speed_kmh, 100.0) * 3.0)
	var wanted := size.y * 0.5 / reach
	_scale = lerpf(_scale, wanted, 0.08) if not _big else wanted
	queue_redraw()


func _draw() -> void:
	var middle := size * (Vector2(0.5, 0.5) if _big else Vector2(0.5, 0.68))
	# North stays up on the big map; the small one turns with the player.
	var turn := 0.0 if _big else -_yaw
	var to_view := Transform2D(turn, Vector2(_scale, _scale), 0.0, middle) * Transform2D(0.0, -_at)
	var view := Rect2(Vector2.ZERO, size).grow(20.0)
	for pass_index in 2:
		for road: Dictionary in _roads:
			var points: PackedVector2Array = to_view * (road.points as PackedVector2Array)
			if not _touches(points, view):
				continue
			var width := maxf(road.width * _scale, 3.0)
			if pass_index == 0:
				draw_polyline(points, EDGE, width + 4.0, true)
			else:
				draw_polyline(points, ROAD, width, true)
	var font := get_theme_default_font()
	for stop: Dictionary in _stops:
		var p: Vector2 = to_view * (stop.at as Vector2)
		if not Rect2(Vector2.ZERO, size).has_point(p):
			continue
		draw_circle(p, 11.0, Color.WHITE)
		draw_circle(p, 9.5, STOPS[stop.sign])
		var wide := font.get_string_size(stop.sign, HORIZONTAL_ALIGNMENT_LEFT, -1, 13).x
		draw_string(font, p + Vector2(-wide / 2.0, 5.0), stop.sign, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, Color.WHITE)
	if _big:
		_draw_names(font, to_view)
		_draw_legend(font)
	if _on_foot:
		_arrow(to_view * _car, _car_yaw + turn, 9.0, Color(0.85, 0.20, 0.16))
	_arrow(middle, _yaw + turn, 13.0, ME)
	# Where north is.
	var north := Vector2.UP.rotated(turn)
	var half := size / 2.0 - Vector2(18.0, 18.0)
	var reach := minf(half.x / maxf(absf(north.x), 0.001), half.y / maxf(absf(north.y), 0.001))
	var edge := size / 2.0 + north * reach
	draw_circle(edge, 12.0, Color(0.04, 0.06, 0.08, 0.85))
	draw_string(font, edge + Vector2(-5.0, 5.5), _north, HORIZONTAL_ALIGNMENT_LEFT, -1, 15, Color(1.0, 0.45, 0.38))
	_draw_scale(font)


## The widest roads first. A name that would lie on another one waits until the
## map shows more room for it.
func _draw_names(font: Font, to_view: Transform2D) -> void:
	var taken: Array[Rect2] = [Rect2(size.x - 170.0, 0.0, 170.0, 40.0 + 28.0 * _legend.size())]
	var done := {}
	var roads := _roads.duplicate()
	roads.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return a.width > b.width)
	var view := Rect2(Vector2.ZERO, size).grow(-60.0)
	for road: Dictionary in roads:
		if road.name == "" or done.has(road.name):
			continue
		var wide := font.get_string_size(road.name, HORIZONTAL_ALIGNMENT_LEFT, -1, 18).x
		var points: PackedVector2Array = road.points
		# Its middle, else some other place along it.
		for share: float in [0.5, 0.3, 0.7, 0.1, 0.9]:
			var p: Vector2 = to_view * points[int((points.size() - 1) * share)]
			if not view.has_point(p):
				continue
			var at := Vector2(minf(p.x + 14.0, size.x - wide - 12.0), p.y - 10.0)
			var box := Rect2(at + Vector2(-4.0, -18.0), Vector2(wide + 8.0, 26.0))
			if taken.any(func(other: Rect2) -> bool: return other.intersects(box)):
				continue
			taken.append(box)
			done[road.name] = true
			draw_string_outline(font, at, road.name, HORIZONTAL_ALIGNMENT_LEFT, -1, 18, 6, EDGE)
			draw_string(font, at, road.name, HORIZONTAL_ALIGNMENT_LEFT, -1, 18, Color.WHITE)
			break


func _draw_legend(font: Font) -> void:
	# On the right: the panel with the time may reach over the left side.
	var at := Vector2(size.x - 150.0, 30.0)
	for line: Array in _legend:
		draw_circle(at, 9.5, STOPS[line[0]])
		draw_string(font, at + Vector2(18.0, 6.0), line[1], HORIZONTAL_ALIGNMENT_LEFT, -1, 17, Color.WHITE)
		at.y += 28.0


func _touches(points: PackedVector2Array, view: Rect2) -> bool:
	var box := Rect2(points[0], Vector2.ZERO)
	for p in points:
		box = box.expand(p)
	return view.intersects(box.grow(1.0))


func _arrow(at: Vector2, angle: float, r: float, color: Color) -> void:
	var shape := PackedVector2Array()
	for p: Vector2 in [Vector2(0, -1.2), Vector2(0.85, 0.95), Vector2(0, 0.5), Vector2(-0.85, 0.95)]:
		shape.append(at + (p * r).rotated(angle))
	draw_colored_polygon(shape, color)
	shape.append(shape[0])
	draw_polyline(shape, Color(0.05, 0.05, 0.05), 2.0, true)


func _draw_scale(font: Font) -> void:
	var length := 50.0
	for step: float in [50.0, 100.0, 200.0, 500.0, 1000.0]:
		if step * _scale < size.x * 0.36:
			length = step
	var a := Vector2(14.0, size.y - 14.0)
	draw_line(a, a + Vector2(length * _scale, 0.0), Color.WHITE, 3.0)
	var text := "%d m" % int(length) if length < 1000.0 else "1 km"
	draw_string(font, a + Vector2(0.0, -7.0), text, HORIZONTAL_ALIGNMENT_LEFT, -1, 14, Color.WHITE)
