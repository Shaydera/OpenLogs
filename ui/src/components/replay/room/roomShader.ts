/** The scene's axes are the 3D library's: right (east), up and backwards (south). */
export const ROOM_VERTEX_SHADER = `
attribute vec2 uvA;
attribute vec2 uvB;
attribute vec2 uvC;
attribute vec2 uvD;
attribute vec4 tint;
attribute vec4 weights;
#ifdef FIGURE
  attribute vec4 bones;
  attribute vec4 boneShares;
  uniform highp sampler2D boneRows;
#endif
uniform vec3 origin;
uniform float size;
varying vec2 vUvA;
varying vec2 vUvB;
varying vec2 vUvC;
varying vec2 vUvD;
varying vec4 vTint;
varying vec4 vWeights;
varying vec3 vNormal;
varying vec3 vPlace;

vec3 toScene(vec3 room) {
  return vec3(-room.y, room.z, -room.x);
}

#ifdef FIGURE
  mat4 boneMatrix(float bone) {
    int row = int(bone);
    return transpose(mat4(texelFetch(boneRows, ivec2(0, row), 0), texelFetch(boneRows, ivec2(1, row), 0), texelFetch(boneRows, ivec2(2, row), 0), vec4(0.0, 0.0, 0.0, 1.0)));
  }
#endif

void main() {
  vUvA = uvA;
  vUvB = uvB;
  vUvC = uvC;
  vUvD = uvD;
  vTint = tint;
  vWeights = weights;
  vec4 place = vec4(position * size + origin, 1.0);
  vec3 facing = normal;
  #ifdef USE_INSTANCING
    place = instanceMatrix * place;
    facing = mat3(instanceMatrix) * facing;
  #endif
  #ifdef FIGURE
    mat4 moved = boneMatrix(bones.x) * boneShares.x + boneMatrix(bones.y) * boneShares.y + boneMatrix(bones.z) * boneShares.z + boneMatrix(bones.w) * boneShares.w;
    place = moved * place;
    facing = mat3(moved) * facing;
  #endif
  vNormal = toScene(facing);
  vPlace = toScene(place.xyz);
  gl_Position = projectionMatrix * viewMatrix * vec4(vPlace, 1.0);
}
`;

export const MIX_CODE = { single: 0, overlay: 1, weights: 2, ground: 3 } as const;

/** Whatever would hide the fight dissolves in a pattern of dots, which unlike transparency needs no sorting. Figures never do. */
export const ROOM_FRAGMENT_SHADER = `
uniform int mixing;
uniform bool cutOut;
uniform bool liquid;
uniform bool textured;
uniform float strength;
uniform sampler2D layerA;
uniform sampler2D layerB;
uniform sampler2D layerC;
uniform sampler2D layerD;
uniform sampler2D maskA;
uniform sampler2D maskB;
uniform sampler2D weightMap;
uniform float ceiling;
#ifdef FIGURE
  uniform bool dead;
#endif
uniform vec3 eye;
uniform vec3 focus;
varying vec2 vUvA;
varying vec2 vUvB;
varying vec2 vUvC;
varying vec2 vUvD;
varying vec4 vTint;
varying vec4 vWeights;
varying vec3 vNormal;
varying vec3 vPlace;

const float CEILING_FADE = 3.0;
const float GROUND_REPEATS = 8.0;
const vec3 SUN = vec3(0.355, 0.862, 0.304);
const vec3 SUNLIGHT = vec3(0.62, 0.56, 0.46);
const vec3 SKYLIGHT = vec3(0.20, 0.23, 0.28);

/** 0 to 1: how much of a surface between the eye and the fight is gone. */
float hidden() {
  float aboveCeiling = (vPlace.y - ceiling) / CEILING_FADE;
  vec3 sight = focus - eye;
  float reach = length(sight);
  sight /= reach;
  float along = dot(vPlace - eye, sight);
  float aside = length(vPlace - eye - sight * along);
  float inTheWay = min((reach - 8.0 - along) / 8.0, (along * 0.55 + 4.0 - aside) / 6.0);
  bool isFloor = vNormal.y >= 0.6 || vPlace.y <= focus.y + 1.5;
  return max(aboveCeiling, isFloor || along <= 0.0 ? 0.0 : inTheWay);
}

float dots() {
  return fract(52.9829189 * fract(dot(floor(gl_FragCoord.xy), vec2(0.06711056, 0.00583715))));
}

void main() {
  #ifndef FIGURE
    if (dots() < hidden()) discard;
  #endif

  float alpha = texture2D(maskA, vUvA).r;
  if (cutOut && alpha < 0.5) discard;
  vec3 color = texture2D(layerA, vUvA).rgb;

  if (liquid) {
    gl_FragColor = textured ? vec4(color * 1.5, 0.93) : vec4(pow(vTint.rgb, vec3(2.2)) * 0.8, 0.55);
    #include <colorspace_fragment>
    return;
  }

  if (mixing == ${MIX_CODE.overlay}) {
    vec3 over = mix(color, texture2D(layerB, vUvB).rgb, texture2D(maskB, vUvB).r);
    color = mix(over, color, vTint.a);
  } else if (mixing == ${MIX_CODE.weights}) {
    color = color * vWeights.x + texture2D(layerB, vUvB).rgb * vWeights.y + texture2D(layerC, vUvC).rgb * vWeights.z + texture2D(layerD, vUvD).rgb * vWeights.w;
  } else if (mixing == ${MIX_CODE.ground}) {
    vec4 share = texture2D(weightMap, vUvA / GROUND_REPEATS);
    color = color * share.x + texture2D(layerB, vUvA).rgb * share.y + texture2D(layerC, vUvA).rgb * share.z + texture2D(layerD, vUvA).rgb * share.w;
  }

  vec3 baked = pow(vTint.rgb, vec3(1.6)) * 1.8;
  float sun = max(dot(normalize(vNormal), SUN), 0.0);
  #ifdef FIGURE
    if (dead) color = vec3(dot(color, vec3(0.2126, 0.7152, 0.0722)));
  #endif
  gl_FragColor = vec4(color * (baked + SKYLIGHT + SUNLIGHT * sun), alpha * strength);
  #include <colorspace_fragment>
}
`;
