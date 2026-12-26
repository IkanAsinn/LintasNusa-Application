// Instruments: printed faces with two needles.
shader_type spatial;
render_mode diffuse_lambert;

uniform sampler2D face : filter_linear_mipmap_anisotropic, repeat_disable;
// Last figures on the two faces.
uniform float top_speed = 180.0;
uniform float top_rpm = 5000.0;
instance uniform float speed = 0.0;
instance uniform float rpm = 0.0;
instance uniform float lit = 0.0;

const vec2 SIZE = vec2(4096.0, 1404.0);

float needle(vec2 p, float share) {
	float a = radians(225.0 - 270.0 * clamp(share, 0.0, 1.0));
	vec2 d = vec2(cos(a), sin(a));
	float along = dot(p, d);
	float off = abs(d.x * p.y - d.y * p.x);
	float width = 15.0 - along * 0.012;
	return smoothstep(width + 6.0, width, off) * step(-90.0, along) * step(along, 545.0);
}

void fragment() {
	float print = texture(face, UV).r;
	vec2 p = vec2(UV.x, 1.0 - UV.y) * SIZE;
	float hand = max(needle(p - vec2(1050.0, 702.0), speed / top_speed), needle(p - vec2(3046.0, 702.0), rpm / top_rpm));
	float hub = max(smoothstep(78.0, 70.0, length(p - vec2(1050.0, 702.0))), smoothstep(78.0, 70.0, length(p - vec2(3046.0, 702.0))));
	vec3 color = mix(vec3(0.010), vec3(0.75), print);
	color = mix(color, vec3(0.80, 0.10, 0.03), hand);
	color = mix(color, vec3(0.03), hub);
	ALBEDO = color;
	EMISSION = (vec3(0.55, 0.75, 0.90) * print * (1.0 - hand) + vec3(1.0, 0.12, 0.04) * hand) * (1.0 - hub) * mix(0.10, 0.42, lit);
	ROUGHNESS = 0.35;
	SPECULAR = 0.3;
}
