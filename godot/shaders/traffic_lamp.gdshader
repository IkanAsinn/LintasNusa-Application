// All lamps of a vehicle in one mesh. Red in the vertex colour tells which one:
// main, day, turn, tail, brake, reverse, rear turn.
shader_type spatial;

uniform vec3 lit[7] : source_color;
uniform vec3 unlit[7] : source_color;
// Main, left turn, right turn, and how far a lamp has to outshine the day.
instance uniform vec4 front : instance_index(2) = vec4(0.0);
// Tail, brake, reverse.
instance uniform vec4 back : instance_index(3) = vec4(0.0);

varying flat int lamp;
varying float side;

void vertex() {
	lamp = int(COLOR.r * 8.0);
	side = VERTEX.x;
}

void fragment() {
	float turn = side > 0.0 ? front.z : front.y;
	float glow = 0.0;
	switch (lamp) {
		case 0: glow = 16.0 * front.x; break;
		case 1: glow = 3.0 * front.w; break;
		case 3: glow = 2.2 * back.x; break;
		case 4: glow = 7.0 * front.w * back.y; break;
		case 5: glow = 4.0 * front.w * back.z; break;
		default: glow = 7.0 * front.w * turn; break;
	}
	ALBEDO = unlit[lamp];
	ROUGHNESS = 0.12;
	SPECULAR = 0.6;
	EMISSION = lit[lamp] * glow;
}
