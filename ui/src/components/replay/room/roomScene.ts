import {
  AdditiveBlending,
  BufferAttribute,
  BufferGeometry,
  DataTexture,
  DoubleSide,
  FloatType,
  FrontSide,
  Group,
  InstancedBufferAttribute,
  InstancedMesh,
  InterleavedBuffer,
  InterleavedBufferAttribute,
  LinearFilter,
  Mesh,
  NormalBlending,
  PerspectiveCamera,
  RGBAFormat,
  RepeatWrapping,
  SRGBColorSpace,
  Scene,
  ShaderMaterial,
  Sphere,
  type Texture,
  TextureLoader,
  Vector3,
  WebGLRenderer,
} from 'three';
import { raidRoomUrl } from '../../../gameData';
import type { FigureModel, FigurePart } from './figureFile';
import { BONE_NUMBERS } from './figurePose';
import { FIELD_OF_VIEW, type Orbit, type RoomPoint, eyeOf } from './orbit';
import { type RoomMesh, WEIGHT_MAP_SIDE } from './roomFile';
import { MIX_CODE, ROOM_FRAGMENT_SHADER, ROOM_VERTEX_SHADER } from './roomShader';

/** Everything higher above the fight than this is cut off. */
const CEILING_YD = 15;
const MAX_PIXEL_RATIO = 2;
const ANISOTROPY = 8;
const UV_NAMES = ['uvA', 'uvB', 'uvC', 'uvD'];
const MISSING_GREY = 110;

export interface ShownFigure {
  actor: number;
  /** The rows of a 3 × 4 matrix per bone, which put the resting model where the figure is. */
  bones: Float32Array<ArrayBuffer>;
  dead: boolean;
}

export interface RoomScene {
  /** Whether textures are still on their way. */
  readonly loading: boolean;
  /** Adds what `render` shows as the figure `actor`. */
  addModel(actor: number, model: FigureModel): void;
  render(orbit: Orbit, figures: ShownFigure[], w: number, h: number, ratio: number): void;
  dispose(): void;
}

interface RoomSceneOptions {
  meshes: RoomMesh[];
  /** Textures whose transparency is an image of its own. */
  masks: ReadonlySet<number>;
  /** The height the fight takes place at. */
  level: number;
  /** A texture has arrived or failed. */
  onChange(): void;
  /** The graphics driver took the canvas away. */
  onLost(): void;
}

type FigureUniforms = { boneRows: { value: DataTexture }; dead: { value: boolean } };

const toScene = ([x, y, z]: RoomPoint) => new Vector3(-y, z, -x);

function plain(value: number): DataTexture {
  const texture = new DataTexture(new Uint8Array([value, value, value, 255]), 1, 1);
  texture.colorSpace = SRGBColorSpace;
  texture.needsUpdate = true;
  return texture;
}

/** Draws a room on `canvas`, transparent around it. Throws where WebGL 2 is missing. */
export function roomScene(canvas: HTMLCanvasElement, { meshes, masks, level, onChange, onLost }: RoomSceneOptions): RoomScene {
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true });
  const scene = new Scene();
  const camera = new PerspectiveCamera(FIELD_OF_VIEW, 1, 1, 2000);
  const loader = new TextureLoader();
  const textures = new Map<string, { value: Texture }>();
  let awaited = 0;
  const freed: { dispose(): void }[] = [];
  const kept = <T extends { dispose(): void }>(resource: T): T => {
    freed.push(resource);
    return resource;
  };
  const missing = kept(plain(MISSING_GREY));
  const opaque = kept(plain(255));
  const hidden = kept(plain(0));
  const eye = { value: new Vector3() };
  const focus = { value: new Vector3() };
  const ceiling = { value: level + CEILING_YD };

  /** A uniform that shows `until` for as long as the texture is not there. */
  const load = (name: string, isColor: boolean, until: Texture): { value: Texture } => {
    const known = textures.get(name);
    if (known) return known;
    const uniform = { value: until };
    const settle = () => {
      awaited--;
      onChange();
    };
    awaited++;
    const texture = kept(
      loader.load(
        raidRoomUrl(`${name}.jpg`),
        () => {
          uniform.value = texture;
          settle();
        },
        undefined,
        settle,
      ),
    );
    texture.flipY = false;
    texture.wrapS = texture.wrapT = RepeatWrapping;
    texture.anisotropy = ANISOTROPY;
    if (isColor) texture.colorSpace = SRGBColorSpace;
    textures.set(name, uniform);
    return uniform;
  };
  const mask = (id: number | null | undefined) => (id != null && masks.has(id) ? load(`${id}-mask`, false, hidden) : { value: opaque });

  const materialOf = (mesh: RoomMesh, figure?: FigureUniforms): ShaderMaterial => {
    const { look, mix, textures: layers } = mesh;
    const layer = (id: number | null | undefined) => (id == null ? { value: missing } : load(`${id}`, true, look === 'glow' ? hidden : missing));
    const seeThrough = look === 'blend' || look === 'glow' || look === 'liquid';
    let weightMap = missing;
    if (mesh.weightMap) {
      weightMap = kept(new DataTexture(mesh.weightMap, WEIGHT_MAP_SIDE, WEIGHT_MAP_SIDE));
      weightMap.minFilter = weightMap.magFilter = LinearFilter;
      weightMap.needsUpdate = true;
    }
    return kept(
      new ShaderMaterial({
        vertexShader: ROOM_VERTEX_SHADER,
        fragmentShader: ROOM_FRAGMENT_SHADER,
        defines: figure ? { FIGURE: '' } : {},
        uniforms: {
          origin: { value: new Vector3(...mesh.origin) },
          size: { value: mesh.size },
          mixing: { value: MIX_CODE[mix] },
          cutOut: { value: look === 'cutOut' },
          liquid: { value: look === 'liquid' },
          textured: { value: layers[0] != null },
          strength: { value: mesh.strength },
          layerA: layer(layers[0]),
          layerB: layer(layers[1]),
          layerC: layer(layers[2]),
          layerD: layer(layers[3]),
          maskA: look === 'solid' || look === 'liquid' ? { value: opaque } : mask(layers[0]),
          maskB: mix === 'overlay' ? mask(layers[1]) : { value: opaque },
          weightMap: { value: weightMap },
          ceiling,
          eye,
          focus,
          ...figure,
        },
        side: mesh.twoSided ? DoubleSide : FrontSide,
        transparent: seeThrough,
        depthWrite: !seeThrough,
        blending: look === 'glow' ? AdditiveBlending : NormalBlending,
      }),
    );
  };

  for (const mesh of meshes) {
    const geometry = kept(geometryOf(mesh));
    const material = materialOf(mesh);
    if (mesh.instances) {
      const count = mesh.instances.length / 12;
      const instanced = kept(new InstancedMesh(geometry, material, count));
      instanced.instanceMatrix = new InstancedBufferAttribute(columnsOf(mesh.instances), 16);
      instanced.frustumCulled = false;
      scene.add(instanced);
    } else {
      scene.add(new Mesh(geometry, material));
    }
  }

  const bodies = new Map<number, { group: Group; uniforms: FigureUniforms }>();
  const geometries = new Map<FigureModel, BufferGeometry[]>();
  const geometriesOf = (model: FigureModel) => {
    const known = geometries.get(model) ?? model.parts.map((part) => kept(figureGeometryOf(part)));
    geometries.set(model, known);
    return known;
  };

  const lost = (event: Event) => {
    event.preventDefault();
    onLost();
  };
  canvas.addEventListener('webglcontextlost', lost);

  return {
    get loading() {
      return awaited > 0;
    },
    addModel(actor, model) {
      const boneRows = kept(new DataTexture(new Float32Array(model.skeleton.length * BONE_NUMBERS), BONE_NUMBERS / 4, model.skeleton.length, RGBAFormat, FloatType));
      const uniforms = { boneRows: { value: boneRows }, dead: { value: false } };
      const group = new Group();
      geometriesOf(model).forEach((geometry, i) => {
        const mesh = new Mesh(geometry, materialOf(model.parts[i].mesh, uniforms));
        // Its bones carry it away from where its geometry says it is.
        mesh.frustumCulled = false;
        group.add(mesh);
      });
      scene.add(group);
      bodies.set(actor, { group, uniforms });
    },
    render(orbit, figures, w, h, ratio) {
      for (const { group } of bodies.values()) group.visible = false;
      for (const { actor, bones, dead } of figures) {
        const body = bodies.get(actor);
        if (!body) continue;
        body.group.visible = true;
        body.uniforms.dead.value = dead;
        body.uniforms.boneRows.value.image.data = bones;
        body.uniforms.boneRows.value.needsUpdate = true;
      }
      const pixelRatio = Math.min(ratio, MAX_PIXEL_RATIO);
      if (canvas.width !== Math.floor(w * pixelRatio) || canvas.height !== Math.floor(h * pixelRatio)) {
        renderer.setPixelRatio(pixelRatio);
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
      }
      eye.value.copy(toScene(eyeOf(orbit)));
      focus.value.copy(toScene(orbit.target));
      camera.position.copy(eye.value);
      camera.lookAt(focus.value);
      renderer.render(scene, camera);
    },
    dispose() {
      canvas.removeEventListener('webglcontextlost', lost);
      for (const resource of freed) resource.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}

function geometryOf(mesh: RoomMesh): BufferGeometry {
  const geometry = new BufferGeometry();
  geometry.setAttribute('position', new InterleavedBufferAttribute(new InterleavedBuffer(mesh.positions, 4), 3, 0, true));
  geometry.setAttribute('normal', new InterleavedBufferAttribute(new InterleavedBuffer(mesh.normals, 4), 3, 0, true));
  mesh.uvs.forEach((uv, i) => geometry.setAttribute(UV_NAMES[i], new BufferAttribute(uv, 2)));
  geometry.setAttribute('tint', new BufferAttribute(mesh.colors, 4, true));
  if (mesh.weights) geometry.setAttribute('weights', new BufferAttribute(mesh.weights, 4, true));
  geometry.setIndex(new BufferAttribute(mesh.indices, 1));
  const half = mesh.size / 2;
  const middle: RoomPoint = [mesh.origin[0] + half, mesh.origin[1] + half, mesh.origin[2] + half];
  // The stored positions are steps, so the library cannot work out itself what is in view.
  geometry.boundingSphere = new Sphere(toScene(middle), half * Math.sqrt(3));
  return geometry;
}

function figureGeometryOf({ mesh, bones, shares }: FigurePart): BufferGeometry {
  const geometry = geometryOf(mesh);
  geometry.setAttribute('bones', new BufferAttribute(bones, 4));
  geometry.setAttribute('boneShares', new BufferAttribute(shares, 4, true));
  return geometry;
}

/** The rows of 3 × 4 matrices as the columns of 4 × 4 ones. */
function columnsOf(rows: Float32Array): Float32Array {
  const count = rows.length / 12;
  const columns = new Float32Array(count * 16);
  for (let i = 0; i < count; i++) {
    for (let row = 0; row < 3; row++) {
      for (let column = 0; column < 4; column++) columns[i * 16 + column * 4 + row] = rows[i * 12 + row * 4 + column];
    }
    columns[i * 16 + 15] = 1;
  }
  return columns;
}
