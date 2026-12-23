// Car paint with a clear coat, black trim, shut lines and road dirt. Also the
// lining of the cabin, which is the same shape seen from inside.
shader_type spatial;

#include "car.gdshaderinc"
#include "coat.gdshaderinc"

uniform bool masked = true;
uniform bool lining = false;
uniform float dirt = 0.35;

void vertex() {
	// The lining lies 32 mm under the skin, and has its holes where that has them.
	place = lining ? VERTEX - NORMAL * 0.032 : VERTEX;
	facing = lining ? -NORMAL : NORMAL;
}

void fragment() {
	vec4 m = masked ? read_mask() : vec4(1.0);
	if (metres(m.r) < (lining ? -0.004 : 0.0) || metres(m.a) < 0.0) {
		discard;
	}
	if (lining) {
		// Cloth above the windows' lower edge, dark panels below.
		float cloth = smoothstep(belt - 0.01, belt + 0.01, place.y);
		vec3 weave = texture(surface_noise, (abs(normalize(facing).y) > 0.6 ? place.xz : place.zy) * 14.0).rgb;
		ALBEDO = mix(vec3(0.050, 0.049, 0.048), vec3(0.40, 0.385, 0.365), cloth) * (0.94 + 0.12 * weave.r);
		ROUGHNESS = mix(0.72, 0.95, cloth);
		SPECULAR = 0.3;
		AO = mix(0.35, 0.8, smoothstep(belt - 0.65, belt + 0.15, place.y));
		AO_LIGHT_AFFECT = 0.2;
	} else {
		float pixel = length(fwidth(place));
		float trim = 1.0 - smoothstep(-0.5 * pixel, 0.5 * pixel, metres(m.g));
		float line = m.b * 0.04;
		float seam = 1.0 - smoothstep(0.0018, 0.0018 + max(0.0012, pixel), line);
		// Thinner than a pixel from afar.
		seam *= min(1.0, 0.0036 / max(pixel, 1e-4) + 0.15);
		vec2 around = place.zy + place.x * vec2(0.7, 0.3);
		vec3 spots = texture(surface_noise, around * 0.9).rgb;
		vec3 fine = texture(surface_noise, around * 7.0).rgb;
		// Mud thrown up by the wheels, and dust on everything flat.
		float low = smoothstep(0.78, 0.26, place.y - ground + (spots.r - 0.5) * 0.28);
		float mud = clamp(low * (0.55 + 0.6 * fine.g), 0.0, 1.0) * dirt;
		mud = max(mud, 0.10 * dirt * fine.b) * (1.0 - 0.55 * wetness);
		vec3 n = normalize(facing);
		float metal, rough, lacquer;
		vec3 color;
		coat(place, n, abs(dot(normalize(VIEW), NORMAL)), surface_noise, color, metal, rough, lacquer);
		ALBEDO = mix(color, vec3(0.022), trim);
		METALLIC = metal * (1.0 - trim) * (1.0 - mud);
		ROUGHNESS = mix(rough, 0.52, trim);
		SPECULAR = 0.5;
		CLEARCOAT = lacquer * (1.0 - trim) * (1.0 - mud);
		CLEARCOAT_ROUGHNESS = 0.03 + 0.25 * mud;
		ALBEDO = mix(ALBEDO, vec3(0.23, 0.165, 0.105) * (0.7 + 0.5 * fine.r), mud * 0.65);
		ROUGHNESS = mix(ROUGHNESS, 0.92, mud);
		// Drops sit on the paint in the rain.
		vec3 beads = texture(surface_noise, vec2(place.x + place.z, place.y + place.z * 0.3) * 9.0).rgb;
		float bead = smoothstep(0.60, 0.72, beads.g) * rain;
		NORMAL = normalize(NORMAL + (VIEW_MATRIX * vec4(beads - 0.5, 0.0)).xyz * bead * 0.6);
		ALBEDO *= 1.0 - 0.95 * seam;
		METALLIC *= 1.0 - seam;
		CLEARCOAT *= 1.0 - seam;
		SPECULAR *= 1.0 - 0.9 * seam;
		AO = 1.0 - 0.45 * (1.0 - smoothstep(0.0, 0.012, line)) - 0.35 * smoothstep(0.53, 0.26, place.y - ground);
		AO_LIGHT_AFFECT = 0.4;
	}
}
