// The cargo body of a truck: boards, sheet metal, cloth and painted pictures.
// Which of them comes from UV.x in steps of 4 (see tools/assets/truckkit.py):
// 0 plain, 1 a picture from `art`, 2 bare wood, 3 painted wood, 4 cloth.
// COLOR.a is how much of the sky a corner sees. Roughness and metal are in UV2;
// a roughness of 0 takes the paint of the cab.
shader_type spatial;

#include "coat.gdshaderinc"

global uniform float wetness;
global uniform sampler2D surface_noise : filter_linear_mipmap, repeat_enable;
uniform sampler2D art : source_color, filter_linear_mipmap_anisotropic, repeat_disable;
// A picture of the garage over the one on the tailgate, which takes this share
// of `art` from its upper left corner.
uniform sampler2D tailgate : source_color, filter_linear_mipmap_anisotropic, repeat_disable;
uniform vec2 gate = vec2(1.0);
uniform bool repainted = false;
uniform sampler2DArray wood_color : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray wood_detail : filter_linear_mipmap_anisotropic, repeat_enable;
// Layer of the boards in building_color.webp.
const float BOARDS = 5.0;
// Height of the road.
uniform float ground = -1.0;

varying vec3 place;
varying vec3 facing;
varying flat int kind;

void vertex() {
	place = VERTEX;
	facing = NORMAL;
	kind = int(UV.x / 4.0 + 0.001);
}

void fragment() {
	vec3 n = normalize(facing);
	vec2 flat_place = abs(n.x) > 0.6 ? place.zy : (abs(n.y) > 0.6 ? place.xz : place.xy);
	vec3 spots = texture(surface_noise, flat_place * 0.55 + 0.13).rgb;
	vec3 fine = texture(surface_noise, flat_place * 4.3).rgb;
	vec2 uv = vec2(UV.x - 4.0 * float(kind), UV.y);
	vec3 color = COLOR.rgb;
	float rough = UV2.x;
	float metal = UV2.y;
	float lacquer = 0.0;
	vec3 slope = vec3(0.0);
	if (UV2.x < 0.01) {
		coat(place, n, abs(dot(normalize(VIEW), NORMAL)), surface_noise, color, metal, rough, lacquer);
		// Brushed on by the body builder, not sprayed in a factory.
		metal *= 0.3;
		rough = max(rough, 0.38 + 0.12 * fine.g);
		lacquer *= 0.35;
	}
	if (kind == 2 || kind == 3) {
		vec3 grain = texture(wood_color, vec3(uv, BOARDS)).rgb;
		vec4 detail = texture(wood_detail, vec3(uv, BOARDS));
		float light = dot(grain, vec3(0.35, 0.5, 0.15));
		// Weather takes the yellow out of wood.
		vec3 bare = mix(vec3(light), grain, 0.55) * 1.7;
		slope = vec3(detail.rg * 2.0 - 1.0, 0.0);
		if (kind == 2) {
			color *= bare;
			rough = max(0.72, detail.b);
		} else {
			// Paint wears off where the grain stands out and at the lower boards.
			float worn = smoothstep(0.60, 0.72, spots.g * 0.45 + fine.r * 0.30 + (0.30 - light) * 0.7 + 0.10);
			color = mix(color * (0.62 + 1.6 * light) * (0.86 + 0.28 * spots.r), bare * 0.8, worn);
			rough = mix(rough + 0.15 * fine.b, 0.85, worn);
			slope *= 0.5 + 0.5 * worn;
		}
	} else if (kind == 1) {
		vec3 picture = texture(art, uv).rgb;
		vec3 other = texture(tailgate, uv / gate).rgb;
		if (repainted && uv.x < gate.x && uv.y < gate.y) {
			picture = other;
		}
		// Scratches and faded spots, never across the whole picture.
		float worn = smoothstep(0.700, 0.735, fine.r * 0.62 + spots.g * 0.38);
		color = mix(picture * (0.92 + 0.16 * spots.r), vec3(0.17, 0.15, 0.13), worn * 0.55);
		rough = mix(0.42, 0.8, worn);
	} else if (kind == 4) {
		// Woven strips.
		vec2 weave = abs(fract(flat_place * 260.0) - 0.5);
		float thread = mix(1.0, 0.86 + 0.28 * max(weave.x, weave.y), smoothstep(0.004, 0.001, length(fwidth(flat_place))));
		color *= thread * (0.86 + 0.26 * spots.r);
	} else {
		color *= 0.93 + 0.14 * fine.b;
	}
	// Dust from the road, thickest low down, and soot in the corners.
	float height = place.y - ground;
	float low = smoothstep(1.35, 0.35, height + (spots.b - 0.5) * 0.5);
	float dust = clamp(low * (0.35 + 0.5 * fine.g) + 0.10 * fine.b + 0.22 * smoothstep(0.75, 1.0, n.y) * spots.r, 0.0, 0.75);
	dust *= 1.0 - 0.6 * wetness;
	color = mix(color, vec3(0.23, 0.175, 0.12) * (0.75 + 0.4 * fine.r), dust * 0.62);
	rough = mix(rough, 0.92, dust);
	metal *= 1.0 - dust;
	// Rain runs down with it: thin dark streaks on whatever stands upright.
	float run = texture(surface_noise, vec2(flat_place.x * 3.1, flat_place.y * 0.09)).g;
	color *= 1.0 - 0.24 * run * run * (1.0 - smoothstep(0.3, 0.7, abs(n.y)));
	float soaked = wetness * (kind == 2 || kind == 3 || kind == 4 ? 1.0 : 0.35);
	ALBEDO = color * mix(1.0, 0.55, soaked);
	ROUGHNESS = mix(rough, rough * 0.45, wetness);
	METALLIC = metal;
	SPECULAR = 0.4;
	CLEARCOAT = lacquer * (1.0 - dust);
	CLEARCOAT_ROUGHNESS = 0.25;
	NORMAL = normalize(NORMAL + (VIEW_MATRIX * MODEL_MATRIX * vec4(abs(n.x) > 0.6 ? slope.zyx : slope.xzy, 0.0)).xyz * 0.6);
	AO = COLOR.a;
	AO_LIGHT_AFFECT = 0.25;
}
