// Power lines as ribbons that face the camera. NORMAL holds the direction of
// the wire and UV.x the side. A wire is never drawn thinner than a pixel;
// it becomes see-through instead.
shader_type spatial;
render_mode cull_disabled, unshaded, shadows_disabled, depth_draw_never;

uniform float radius = 0.011;
uniform vec3 color : source_color = vec3(0.05, 0.05, 0.055);
varying float cover;

void vertex() {
	vec3 p = (MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec3 along = normalize((MODELVIEW_MATRIX * vec4(NORMAL, 0.0)).xyz);
	vec3 side = normalize(cross(along, p) + vec3(0.0, 1e-6, 0.0));
	float pixel = 2.0 * abs(p.z) / (abs(PROJECTION_MATRIX[1][1]) * VIEWPORT_SIZE.y);
	float wide = max(radius, pixel * 0.65);
	cover = clamp(radius / wide, 0.0, 1.0);
	POSITION = PROJECTION_MATRIX * vec4(p + side * UV.x * wide, 1.0);
}

void fragment() {
	ALBEDO = color * 0.4;
	ALPHA = cover * 0.95;
}
