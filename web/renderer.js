import * as THREE from "three";
import { soundEngine } from "./audio.js";

const WORLD_SIZE = 256;
const WATER_LEVEL = 0.24;

const FACTION_COLORS = {
  0: 0x2dd4bf,   // Player (Teal/Cyan)
  1: 0xef4444,   // Red Raiders (Crimson)
  2: 0xf59e0b,   // Iron Syndicate (Amber)
  3: 0xa855f7,   // Sky Pirates (Purple)
  4: 0x84cc16,   // Grub Swarm (Lime)
  250: 0x78350f, // Wildlife (Bear Brown)
  251: 0x991b1b, // Bosses (Patrol Heli / Bradley / Grubs)
};

const TIER_COLORS = [
  0x9a6b3f, // Wood
  0x94a3b8, // Stone
  0x475569, // Sheet Metal
];

const BIOME_COLORS = [
  new THREE.Color(0x0b3954), // 0 DeepWater
  new THREE.Color(0x16697a), // 1 ShallowWater
  new THREE.Color(0xe6cc95), // 2 Beach
  new THREE.Color(0x5d8b46), // 3 Grassland
  new THREE.Color(0x3a6435), // 4 Forest
  new THREE.Color(0x6c727a), // 5 Highland
  new THREE.Color(0x7c7468), // 6 Monument concrete
];

class IslandRenderer {
  constructor() {
    this.canvas = null;
    this.scene = null;
    this.camera = null;
    this.renderer = null;
    this.sunLight = null;
    this.hemiLight = null;
    this.waterMesh = null;
    this.terrainMesh = null;
    this.domeGroup = null;

    // Entity mesh maps (id -> THREE.Group)
    this.unitMeshes = new Map();
    this.buildingMeshes = new Map();
    this.nodeMeshes = new Map();
    this.lootMeshes = new Map();
    this.projMeshes = new Map();
    this.territoryMeshes = [];
    this.radZoneMeshes = [];
    this.monumentGroups = [];
    this.fogMesh = null;
    this.fogTex = null;
    this.fogData = null;

    // Transient FX
    this.particles = [];
    this.chevrons = [];
    this.popups = [];

    // Build Ghost
    this.buildGhost = null;
    this.buildGhostKind = -1;
    this.buildGhostPos = new THREE.Vector3(128, 0, 128);

    // Camera rig
    this.camTarget = new THREE.Vector3(128, 0, 128);
    this.camYaw = 0.65;
    this.camDist = 52;
    this.camPitch = 0.88;
    this.keys = new Set();

    // Pointer / Marquee / Picking
    this.raycaster = new THREE.Raycaster();
    this.mouseNdc = new THREE.Vector2();
    this.isDraggingBox = false;
    this.dragAdditive = false;
    this.isOrbiting = false;
    this.dragStart = { x: 0, y: 0 };
    this.dragEnd = { x: 0, y: 0 };
    this.lastMouse = { x: 0, y: 0 };
    this.marqueeEl = null;
    this.popupLayer = null;

    // Callbacks wired by Rust/WASM
    this.callbacks = {
      onBoxSelect: null,
      onSingleSelect: null,
      onRightClick: null,
      onBuildClick: null,
      onBuildHover: null,
      onCancelMode: null,
    };

    // Cached entity screen-pick metadata
    this.latestUnits = [];
    this.latestBuildings = [];
    this.latestNodes = [];
    this.latestLoot = [];

    this.clock = new THREE.Clock();
    this.animTime = 0;
    this.initialized = false;
  }

  init(canvasId) {
    if (this.initialized) return;
    this.canvas = document.getElementById(canvasId);
    if (!this.canvas) {
      console.error("Canvas not found:", canvasId);
      return;
    }

    this.scene = new THREE.Scene();
    this.scene.background = new THREE.Color(0x7cc4e8);
    this.scene.fog = new THREE.FogExp2(0x7cc4e8, 0.0042);

    const w = window.innerWidth;
    const h = window.innerHeight;
    this.camera = new THREE.PerspectiveCamera(48, w / h, 0.5, 500);

    this.renderer = new THREE.WebGLRenderer({
      canvas: this.canvas,
      antialias: true,
      powerPreference: "high-performance",
    });
    this.renderer.setSize(w, h);
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.05;

    // Lights
    this.hemiLight = new THREE.HemisphereLight(0xdbeafe, 0x3b4d2b, 0.72);
    this.scene.add(this.hemiLight);

    this.sunLight = new THREE.DirectionalLight(0xfff4d6, 1.55);
    this.sunLight.position.set(170, 120, 90);
    this.sunLight.castShadow = true;
    this.sunLight.shadow.mapSize.set(2048, 2048);
    this.sunLight.shadow.camera.near = 10;
    this.sunLight.shadow.camera.far = 360;
    const d = 145;
    this.sunLight.shadow.camera.left = -d;
    this.sunLight.shadow.camera.right = d;
    this.sunLight.shadow.camera.top = d;
    this.sunLight.shadow.camera.bottom = -d;
    this.sunLight.shadow.bias = -0.0008;
    this.scene.add(this.sunLight);
    this.scene.add(this.sunLight.target);
    this.sunLight.target.position.set(128, 0, 128);

    // Animated Ocean Plane
    const waterGeo = new THREE.PlaneGeometry(WORLD_SIZE * 2.2, WORLD_SIZE * 2.2, 48, 48);
    waterGeo.rotateX(-Math.PI / 2);
    const waterMat = new THREE.MeshStandardMaterial({
      color: 0x0e7490,
      roughness: 0.25,
      metalness: 0.15,
      transparent: true,
      opacity: 0.84,
      flatShading: true,
    });
    this.waterMesh = new THREE.Mesh(waterGeo, waterMat);
    this.waterMesh.position.set(WORLD_SIZE * 0.5, 0.05, WORLD_SIZE * 0.5);
    this.waterMesh.receiveShadow = true;
    this.scene.add(this.waterMesh);

    // Create Marquee Box + Floating Popup DOM overlays
    this.marqueeEl = document.getElementById("marquee-box");
    this.popupLayer = document.getElementById("popup-layer");

    this.setupInputListeners();
    window.addEventListener("resize", () => this.onResize());
    this.initialized = true;
  }

  setCallbacks(cbs) {
    Object.assign(this.callbacks, cbs);
  }

  onResize() {
    if (!this.renderer || !this.camera) return;
    const w = window.innerWidth;
    const h = window.innerHeight;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(w, h);
  }

  initTerrain(gridW, gridH, heights, biomes, monumentsBuf) {
    if (!this.initialized) this.init("game-canvas");

    if (this.terrainMesh) {
      this.scene.remove(this.terrainMesh);
      this.terrainMesh.geometry.dispose();
      this.terrainMesh.material.dispose();
    }
    for (const mg of this.monumentGroups) this.scene.remove(mg);
    this.monumentGroups = [];
    this.clearPool(this.unitMeshes);
    this.clearPool(this.buildingMeshes);
    this.clearPool(this.nodeMeshes);
    this.clearPool(this.lootMeshes);
    this.clearPool(this.projMeshes);
    for (const m of this.territoryMeshes) this.scene.remove(m);
    this.territoryMeshes = [];
    for (const r of this.radZoneMeshes) this.scene.remove(r);
    this.radZoneMeshes = [];

    const geo = new THREE.PlaneGeometry(WORLD_SIZE, WORLD_SIZE, gridW - 1, gridH - 1);
    geo.rotateX(-Math.PI / 2);
    const posAttr = geo.attributes.position;
    const colors = new Float32Array(posAttr.count * 3);

    for (let gz = 0; gz < gridH; gz++) {
      for (let gx = 0; gx < gridW; gx++) {
        const idx = gz * gridW + gx;
        const h = heights[idx];
        const y = h < WATER_LEVEL ? (h - WATER_LEVEL) * 14.0 : (h - WATER_LEVEL) * 18.0;
        posAttr.setY(idx, y);

        const b = biomes[idx] || 0;
        const col = BIOME_COLORS[Math.min(b, BIOME_COLORS.length - 1)].clone();
        const shade = 0.92 + ((gx * 37 + gz * 17) % 13) * 0.012;
        col.multiplyScalar(shade);
        colors[idx * 3] = col.r;
        colors[idx * 3 + 1] = col.g;
        colors[idx * 3 + 2] = col.b;
      }
    }

    geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    geo.computeVertexNormals();

    const mat = new THREE.MeshStandardMaterial({
      vertexColors: true,
      roughness: 0.88,
      metalness: 0.04,
      flatShading: true,
    });
    this.terrainMesh = new THREE.Mesh(geo, mat);
    this.terrainMesh.position.set(WORLD_SIZE * 0.5, 0, WORLD_SIZE * 0.5);
    this.terrainMesh.receiveShadow = true;
    this.scene.add(this.terrainMesh);

    // Terrain-hugging 3D Tactical Fog of War overlay (64x64 smooth DataTexture)
    if (this.fogMesh) {
      this.scene.remove(this.fogMesh);
      this.fogMesh.geometry.dispose();
      this.fogMesh.material.dispose();
      if (this.fogTex) this.fogTex.dispose();
    }
    const fogGeo = new THREE.PlaneGeometry(WORLD_SIZE, WORLD_SIZE, 63, 63);
    fogGeo.rotateX(-Math.PI / 2);
    const fPos = fogGeo.attributes.position;
    for (let fz = 0; fz < 64; fz++) {
      for (let fx = 0; fx < 64; fx++) {
        const gx = Math.min(gridW - 1, Math.floor((fx / 63) * (gridW - 1)));
        const gz = Math.min(gridH - 1, Math.floor((fz / 63) * (gridH - 1)));
        const h = heights[gz * gridW + gx];
        const y = Math.max(0.2, (h - WATER_LEVEL) * 18.0) + 0.55;
        fPos.setY(fz * 64 + fx, y);
      }
    }
    this.fogData = new Uint8Array(64 * 64 * 4);
    this.fogTex = new THREE.DataTexture(this.fogData, 64, 64, THREE.RGBAFormat);
    this.fogTex.magFilter = THREE.LinearFilter;
    this.fogTex.minFilter = THREE.LinearFilter;
    this.fogTex.flipY = true;
    this.fogTex.needsUpdate = true;
    const fogMat = new THREE.MeshBasicMaterial({
      map: this.fogTex,
      transparent: true,
      depthWrite: false,
    });
    this.fogMesh = new THREE.Mesh(fogGeo, fogMat);
    this.fogMesh.position.set(WORLD_SIZE * 0.5, 0, WORLD_SIZE * 0.5);
    this.fogMesh.renderOrder = 4;
    this.scene.add(this.fogMesh);

    // Build all 4 Monuments (Dome, Offshore Oil Rig, Launch Site, Gas Station)!
    if (monumentsBuf && monumentsBuf.length >= 4) {
      for (let i = 0; i < monumentsBuf.length; i += 4) {
        const kind = monumentsBuf[i] | 0;
        const mx = monumentsBuf[i + 1];
        const my = monumentsBuf[i + 2];
        const mz = monumentsBuf[i + 3];
        let mGroup = null;
        if (kind === 0) mGroup = this.createDomeMonument();
        else if (kind === 1) mGroup = this.createOilRigMonument();
        else if (kind === 2) mGroup = this.createLaunchSiteMonument();
        else mGroup = this.createGasStationMonument();
        mGroup.position.set(mx, kind === 1 ? 0 : my, mz);
        this.scene.add(mGroup);
        this.monumentGroups.push(mGroup);
      }
    }
  }

  createOilRigMonument() {
    const g = new THREE.Group();
    const steelMat = new THREE.MeshStandardMaterial({ color: 0x334155, metalness: 0.65, roughness: 0.45, flatShading: true });
    const yellowMat = new THREE.MeshStandardMaterial({ color: 0xd97706, roughness: 0.6, metalness: 0.3, flatShading: true });
    const deckMat = new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.75, flatShading: true });

    // 4 massive legs rising out of the ocean
    for (const [lx, lz] of [[-5, -5], [5, -5], [-5, 5], [5, 5]]) {
      const leg = new THREE.Mesh(new THREE.CylinderGeometry(0.65, 0.85, 8.0, 6), yellowMat);
      leg.position.set(lx, 0.2, lz);
      g.add(leg);
    }
    // Main platform deck
    const deck = new THREE.Mesh(new THREE.BoxGeometry(13.5, 0.9, 13.5), deckMat);
    deck.position.y = 3.5;
    deck.castShadow = true;
    deck.receiveShadow = true;
    g.add(deck);
    // Helipad ring
    const pad = new THREE.Mesh(
      new THREE.RingGeometry(2.6, 3.3, 20),
      new THREE.MeshBasicMaterial({ color: 0xfacc15, side: THREE.DoubleSide })
    );
    pad.rotation.x = -Math.PI / 2;
    pad.position.set(-2.2, 4.02, 1.5);
    g.add(pad);
    // Derrick crane tower + red beacon
    const derrick = new THREE.Mesh(new THREE.ConeGeometry(2.4, 9.5, 4), steelMat);
    derrick.position.set(3.4, 8.6, -2.5);
    derrick.rotation.y = Math.PI / 4;
    const beacon = new THREE.Mesh(new THREE.SphereGeometry(0.5, 8, 8), new THREE.MeshBasicMaterial({ color: 0xef4444 }));
    beacon.position.set(3.4, 13.6, -2.5);
    g.add(derrick, beacon);
    return g;
  }

  createLaunchSiteMonument() {
    const g = new THREE.Group();
    const concMat = new THREE.MeshStandardMaterial({ color: 0x64748b, roughness: 0.95, flatShading: true });
    const whiteMat = new THREE.MeshStandardMaterial({ color: 0xe2e8f0, roughness: 0.5, flatShading: true });
    const redMat = new THREE.MeshStandardMaterial({ color: 0xdc2626, roughness: 0.6, flatShading: true });
    const gantryMat = new THREE.MeshStandardMaterial({ color: 0x7c2d12, roughness: 0.75, flatShading: true });

    const pad = new THREE.Mesh(new THREE.BoxGeometry(14.0, 0.5, 14.0), concMat);
    pad.position.y = 0.25;
    pad.receiveShadow = true;
    const rocketBody = new THREE.Mesh(new THREE.CylinderGeometry(1.1, 1.3, 10.5, 8), whiteMat);
    rocketBody.position.y = 5.6;
    const rocketNose = new THREE.Mesh(new THREE.ConeGeometry(1.1, 2.8, 8), redMat);
    rocketNose.position.y = 12.2;
    const gantry = new THREE.Mesh(new THREE.BoxGeometry(1.8, 11.0, 1.8), gantryMat);
    gantry.position.set(3.2, 5.5, 0);
    g.add(pad, rocketBody, rocketNose, gantry);
    g.traverse((c) => { if (c.isMesh) { c.castShadow = true; c.receiveShadow = true; } });
    return g;
  }

  createGasStationMonument() {
    const g = new THREE.Group();
    const roofMat = new THREE.MeshStandardMaterial({ color: 0xb91c1c, roughness: 0.7, flatShading: true });
    const wallMat = new THREE.MeshStandardMaterial({ color: 0xd6d3d1, roughness: 0.85, flatShading: true });
    const store = new THREE.Mesh(new THREE.BoxGeometry(5.5, 2.4, 3.6), wallMat);
    store.position.set(-1.5, 1.2, -1.2);
    const canopy = new THREE.Mesh(new THREE.BoxGeometry(7.2, 0.45, 4.4), roofMat);
    canopy.position.set(1.5, 3.2, 1.5);
    for (const [px, pz] of [[-1.6, 0.0], [4.4, 0.0], [-1.6, 3.0], [4.4, 3.0]]) {
      const p = new THREE.Mesh(new THREE.CylinderGeometry(0.18, 0.18, 3.2, 5), wallMat);
      p.position.set(px, 1.6, pz);
      g.add(p);
    }
    g.add(store, canopy);
    g.traverse((c) => { if (c.isMesh) { c.castShadow = true; c.receiveShadow = true; } });
    return g;
  }

  createDomeMonument() {
    const g = new THREE.Group();
    // Rusty geodesic sphere tank ("The Dome")
    const rustMat = new THREE.MeshStandardMaterial({
      color: 0x8c4a32,
      roughness: 0.78,
      metalness: 0.45,
      flatShading: true,
    });
    const steelMat = new THREE.MeshStandardMaterial({
      color: 0x475569,
      roughness: 0.6,
      metalness: 0.65,
      flatShading: true,
    });

    const dome = new THREE.Mesh(new THREE.IcosahedronGeometry(5.6, 1), rustMat);
    dome.position.y = 4.6;
    dome.castShadow = true;
    dome.receiveShadow = true;
    g.add(dome);

    // Support stilts
    for (let i = 0; i < 6; i++) {
      const a = (i / 6) * Math.PI * 2;
      const leg = new THREE.Mesh(new THREE.CylinderGeometry(0.35, 0.45, 4.0, 5), steelMat);
      leg.position.set(Math.cos(a) * 4.4, 2.0, Math.sin(a) * 4.4);
      leg.castShadow = true;
      g.add(leg);
    }

    // Concrete pad ring
    const pad = new THREE.Mesh(
      new THREE.CylinderGeometry(8.5, 9.0, 0.35, 16),
      new THREE.MeshStandardMaterial({ color: 0x6b7280, roughness: 0.95, flatShading: true })
    );
    pad.position.y = 0.15;
    pad.receiveShadow = true;
    g.add(pad);

    // Subtle warning beacon light on top of Dome
    const beacon = new THREE.Mesh(
      new THREE.SphereGeometry(0.45, 8, 8),
      new THREE.MeshBasicMaterial({ color: 0xf97316 })
    );
    beacon.position.y = 10.6;
    g.add(beacon);

    return g;
  }

  clearPool(map) {
    for (const obj of map.values()) {
      this.scene.remove(obj);
    }
    map.clear();
  }

  focusCamera(x, z) {
    this.camTarget.x = Math.max(8, Math.min(WORLD_SIZE - 8, x));
    this.camTarget.z = Math.max(8, Math.min(WORLD_SIZE - 8, z));
  }

  setBuildGhost(kindCode, valid) {
    if (kindCode < 0) {
      if (this.buildGhost) {
        this.scene.remove(this.buildGhost);
        this.buildGhost = null;
      }
      this.buildGhostKind = -1;
      return;
    }
    if (this.buildGhostKind !== kindCode || !this.buildGhost) {
      if (this.buildGhost) this.scene.remove(this.buildGhost);
      this.buildGhost = this.createBuildingMesh(kindCode, 0, 0, true);
      this.scene.add(this.buildGhost);
      this.buildGhostKind = kindCode;
    }
    const tint = valid ? 0x22c55e : 0xef4444;
    this.buildGhost.traverse((child) => {
      if (child.isMesh && child.material) {
        child.material.color.setHex(tint);
        child.material.opacity = 0.52;
        child.material.transparent = true;
      }
    });
    this.buildGhost.position.copy(this.buildGhostPos);
  }

  syncFrame(
    unitsBuf,
    buildingsBuf,
    nodesBuf,
    lootBuf,
    projBuf,
    territoriesBuf,
    radZonesBuf,
    fxBuf,
    fogBuf,
    selectedIds,
    timeOfDay
  ) {
    if (!this.initialized) return;
    const dt = Math.min(this.clock.getDelta(), 0.05);
    this.animTime += dt;

    this.updateCamera(dt);
    this.updateDayNight(timeOfDay);
    this.updateWater();

    const selectedSet = new Set(selectedIds);
    this.syncUnits(unitsBuf, selectedSet);
    this.syncBuildings(buildingsBuf, selectedSet);
    this.syncNodes(nodesBuf);
    this.syncLoot(lootBuf);
    this.syncProjectiles(projBuf);
    this.syncTerritories(territoriesBuf);
    this.syncRadZones(radZonesBuf);
    this.syncFog(fogBuf);
    this.processFx(fxBuf);
    this.updateTransientFx(dt);

    if (this.buildGhost) {
      this.buildGhost.position.copy(this.buildGhostPos);
    }

    this.renderer.render(this.scene, this.camera);
  }

  syncFog(fogBuf) {
    if (!this.fogTex || !this.fogData || !fogBuf || fogBuf.length !== 4096) return;
    for (let i = 0; i < 4096; i++) {
      const v = fogBuf[i];
      const o = i * 4;
      this.fogData[o] = 8;
      this.fogData[o + 1] = 15;
      this.fogData[o + 2] = 28;
      // 0 = unexplored shroud, 1 = explored dim mist, 2 = live clear vision
      this.fogData[o + 3] = v === 2 ? 0 : v === 1 ? 82 : 172;
    }
    this.fogTex.needsUpdate = true;
  }

  updateDayNight(tod) {
    // tod: 0.0 = midnight, 0.25 = sunrise, 0.5 = noon, 0.75 = sunset
    const sunAngle = (tod - 0.25) * Math.PI * 2;
    const sunElev = Math.sin(sunAngle); // -1..1
    const sunHoriz = Math.cos(sunAngle);

    const dayFactor = THREE.MathUtils.clamp((sunElev + 0.15) / 0.55, 0, 1);
    const sunsetFactor = THREE.MathUtils.clamp(1.0 - Math.abs(sunElev - 0.08) * 3.8, 0, 1);

    this.sunLight.position.set(
      128 + sunHoriz * 140,
      Math.max(18, Math.abs(sunElev) * 135 + 20),
      128 + 65
    );

    const daySky = new THREE.Color(0x7cc4e8);
    const sunsetSky = new THREE.Color(0xe78a52);
    const nightSky = new THREE.Color(0x0f1c30);

    const skyCol = nightSky.clone().lerp(daySky, dayFactor).lerp(sunsetSky, sunsetFactor * 0.65);
    this.scene.background.copy(skyCol);
    this.scene.fog.color.copy(skyCol);

    const daySun = new THREE.Color(0xfff6dd);
    const sunsetSun = new THREE.Color(0xff944d);
    const moonSun = new THREE.Color(0x7aa2d8);
    this.sunLight.color
      .copy(moonSun)
      .lerp(daySun, dayFactor)
      .lerp(sunsetSun, sunsetFactor * 0.75);
    this.sunLight.intensity = 0.55 + dayFactor * 1.15;
    this.hemiLight.intensity = 0.38 + dayFactor * 0.42;
  }

  updateWater() {
    if (!this.waterMesh) return;
    this.waterMesh.position.y = 0.02 + Math.sin(this.animTime * 1.6) * 0.11;
  }

  updateCamera(dt) {
    const panSpeed = (28 + this.camDist * 0.65) * dt;
    const forward = new THREE.Vector3(-Math.sin(this.camYaw), 0, -Math.cos(this.camYaw));
    const right = new THREE.Vector3(Math.cos(this.camYaw), 0, -Math.sin(this.camYaw));

    if (this.keys.has("KeyW") || this.keys.has("ArrowUp")) {
      this.camTarget.addScaledVector(forward, panSpeed);
    }
    if (this.keys.has("KeyS") || this.keys.has("ArrowDown")) {
      this.camTarget.addScaledVector(forward, -panSpeed);
    }
    if (this.keys.has("KeyD") || this.keys.has("ArrowRight")) {
      this.camTarget.addScaledVector(right, panSpeed);
    }
    if (this.keys.has("KeyA") || this.keys.has("ArrowLeft")) {
      this.camTarget.addScaledVector(right, -panSpeed);
    }
    if (this.keys.has("KeyQ")) {
      this.camYaw -= 1.6 * dt;
    }
    if (this.keys.has("KeyE")) {
      this.camYaw += 1.6 * dt;
    }

    this.camTarget.x = THREE.MathUtils.clamp(this.camTarget.x, 8, WORLD_SIZE - 8);
    this.camTarget.z = THREE.MathUtils.clamp(this.camTarget.z, 8, WORLD_SIZE - 8);

    const horiz = Math.cos(this.camPitch) * this.camDist;
    const vert = Math.sin(this.camPitch) * this.camDist;
    this.camera.position.set(
      this.camTarget.x + Math.sin(this.camYaw) * horiz,
      this.camTarget.y + vert,
      this.camTarget.z + Math.cos(this.camYaw) * horiz
    );
    this.camera.lookAt(this.camTarget);
  }

  // ---- ENTITY SYNCING ----

  syncUnits(buf, selectedSet) {
    const stride = 13;
    const seen = new Set();
    this.latestUnits = [];

    for (let i = 0; i < buf.length; i += stride) {
      const id = buf[i] | 0;
      const faction = buf[i + 1] | 0;
      const x = buf[i + 2];
      const y = buf[i + 3];
      const z = buf[i + 4];
      const yaw = buf[i + 5];
      const hpRatio = buf[i + 6];
      const weaponCode = buf[i + 7] | 0;
      const roleCode = buf[i + 8] | 0;
      const hasArmor = buf[i + 9] > 0.5;
      const carryRatio = buf[i + 10];
      const swing = buf[i + 11];
      const unitKind = buf[i + 12] | 0;

      seen.add(id);
      this.latestUnits.push({ id, faction, x, y, z, unitKind });

      let mesh = this.unitMeshes.get(id);
      if (!mesh || mesh.userData.unitKind !== unitKind) {
        if (mesh) this.scene.remove(mesh);
        mesh = unitKind === 0 ? this.createUnitMesh(faction) : this.createSpecialUnitMesh(unitKind, faction);
        mesh.userData.unitKind = unitKind;
        this.unitMeshes.set(id, mesh);
        this.scene.add(mesh);
      }

      const isAir = unitKind === 3 || unitKind === 4 || unitKind === 6;
      const bob = isAir
        ? Math.sin(this.animTime * 2.8 + id) * 0.45
        : unitKind === 1
        ? Math.sin(this.animTime * 3.5 + id) * 0.14
        : Math.abs(Math.sin(this.animTime * 9.0 + id)) * 0.12;
      mesh.position.set(x, y + bob, z);
      mesh.rotation.y = yaw;

      // Spin rotors on Minicopters & Patrol Helis!
      if (mesh.userData.rotor) {
        mesh.userData.rotor.rotation.y += 0.55;
      }

      const sel = selectedSet.has(id);
      if (mesh.userData.selRing) {
        mesh.userData.selRing.visible = sel;
        if (sel) mesh.userData.selRing.rotation.z = this.animTime * 1.5;
      }

      if (unitKind === 0) {
        mesh.userData.armor.visible = hasArmor;
        mesh.userData.pack.visible = carryRatio > 0.05;
        mesh.userData.pack.scale.setScalar(0.75 + carryRatio * 0.65);
        const wGroup = mesh.userData.weapons;
        for (let wi = 0; wi < wGroup.length; wi++) {
          wGroup[wi].visible = wi === weaponCode;
        }
        mesh.userData.armPivot.rotation.x = -swing * 1.1;
        const roleColors = [0x94a3b8, 0x4ade80, 0x38bdf8, 0xf97316];
        mesh.userData.roleDot.material.color.setHex(roleColors[roleCode] || 0x94a3b8);
      }

      const showHp = sel || hpRatio < 0.99 || unitKind === 6 || unitKind === 7;
      mesh.userData.hpBg.visible = showHp;
      mesh.userData.hpFill.visible = showHp;
      if (showHp) {
        const halfW = mesh.userData.hpHalfW || 0.65;
        mesh.userData.hpFill.scale.x = Math.max(0.02, hpRatio);
        mesh.userData.hpFill.position.x = -(1.0 - hpRatio) * halfW;
        mesh.userData.hpFill.material.color.setHex(
          unitKind === 6 || unitKind === 7
            ? 0xef4444
            : hpRatio > 0.5
            ? 0x22c55e
            : hpRatio > 0.25
            ? 0xf59e0b
            : 0xef4444
        );
        mesh.userData.hpPivot.lookAt(this.camera.position);
      }
    }

    for (const [id, mesh] of this.unitMeshes.entries()) {
      if (!seen.has(id)) {
        this.scene.remove(mesh);
        this.unitMeshes.delete(id);
      }
    }
  }

  createSpecialUnitMesh(kind, faction) {
    const g = new THREE.Group();
    const fCol = FACTION_COLORS[faction] || 0xffffff;
    const fMat = new THREE.MeshStandardMaterial({ color: fCol, roughness: 0.55, flatShading: true });
    const darkMat = new THREE.MeshStandardMaterial({ color: 0x1e293b, metalness: 0.65, roughness: 0.4, flatShading: true });
    const metalMat = new THREE.MeshStandardMaterial({ color: 0x475569, metalness: 0.6, roughness: 0.45, flatShading: true });
    let rotor = null;
    let hpY = 3.2;
    let hpW = 1.6;
    let selR = 1.8;

    if (kind === 1) {
      // GUNBOAT RHIB
      const hull = new THREE.Mesh(new THREE.BoxGeometry(1.7, 0.75, 3.8), darkMat);
      hull.position.y = 0.4;
      const bow = new THREE.Mesh(new THREE.ConeGeometry(1.15, 1.5, 4), fMat);
      bow.rotation.x = Math.PI / 2;
      bow.rotation.y = Math.PI / 4;
      bow.position.set(0, 0.45, 2.4);
      const cabin = new THREE.Mesh(new THREE.BoxGeometry(1.2, 0.9, 1.2), fMat);
      cabin.position.set(0, 1.1, -0.3);
      const gun = new THREE.Mesh(new THREE.CylinderGeometry(0.1, 0.12, 1.4, 5), darkMat);
      gun.rotation.x = Math.PI / 2;
      gun.position.set(0, 1.25, 1.4);
      g.add(hull, bow, cabin, gun);
      selR = 2.4;
      hpY = 2.8;
    } else if (kind === 2) {
      // ARMORED RAID CAR
      const chassis = new THREE.Mesh(new THREE.BoxGeometry(2.1, 0.85, 3.8), metalMat);
      chassis.position.y = 0.85;
      const cab = new THREE.Mesh(new THREE.BoxGeometry(1.85, 0.85, 2.0), fMat);
      cab.position.set(0, 1.65, -0.2);
      const turret = new THREE.Mesh(new THREE.BoxGeometry(0.45, 0.4, 1.4), darkMat);
      turret.position.set(0, 2.25, 0.4);
      const wheelMat = new THREE.MeshStandardMaterial({ color: 0x0f172a, roughness: 0.9 });
      for (const [wx, wz] of [[-1.15, 1.2], [1.15, 1.2], [-1.15, -1.2], [1.15, -1.2]]) {
        const w = new THREE.Mesh(new THREE.CylinderGeometry(0.5, 0.5, 0.4, 8), wheelMat);
        w.rotation.z = Math.PI / 2;
        w.position.set(wx, 0.5, wz);
        g.add(w);
      }
      g.add(chassis, cab, turret);
      selR = 2.4;
      hpY = 3.4;
    } else if (kind === 3) {
      // MINICOPTER
      const body = new THREE.Mesh(new THREE.BoxGeometry(1.2, 0.95, 2.2), fMat);
      body.position.y = 0.7;
      const tail = new THREE.Mesh(new THREE.BoxGeometry(0.3, 0.3, 2.4), darkMat);
      tail.position.set(0, 0.8, -2.0);
      const skidL = new THREE.Mesh(new THREE.BoxGeometry(0.15, 0.15, 2.4), darkMat);
      skidL.position.set(-0.75, 0.1, 0);
      const skidR = skidL.clone();
      skidR.position.x = 0.75;
      rotor = new THREE.Group();
      rotor.position.set(0, 1.55, 0);
      const b1 = new THREE.Mesh(new THREE.BoxGeometry(4.4, 0.08, 0.25), darkMat);
      const b2 = new THREE.Mesh(new THREE.BoxGeometry(0.25, 0.08, 4.4), darkMat);
      rotor.add(b1, b2);
      g.add(body, tail, skidL, skidR, rotor);
      selR = 2.2;
      hpY = 2.6;
    } else if (kind === 4) {
      // HOT AIR BALLOON
      const env = new THREE.Mesh(new THREE.DodecahedronGeometry(2.6, 1), fMat);
      env.position.y = 3.6;
      env.scale.set(1.0, 1.25, 1.0);
      const stripe = new THREE.Mesh(
        new THREE.TorusGeometry(2.45, 0.22, 6, 14),
        new THREE.MeshBasicMaterial({ color: 0xfef08a })
      );
      stripe.rotation.x = Math.PI / 2;
      stripe.position.y = 3.6;
      const basket = new THREE.Mesh(
        new THREE.BoxGeometry(1.4, 1.0, 1.4),
        new THREE.MeshStandardMaterial({ color: 0x92400e, roughness: 0.9, flatShading: true })
      );
      basket.position.y = 0.5;
      const flame = new THREE.Mesh(new THREE.ConeGeometry(0.35, 0.8, 5), new THREE.MeshBasicMaterial({ color: 0xf97316 }));
      flame.position.y = 1.45;
      g.add(env, stripe, basket, flame);
      selR = 2.6;
      hpY = 7.4;
    } else if (kind === 5) {
      // GRIZZLY BEAR
      const bearMat = new THREE.MeshStandardMaterial({ color: 0x5c3317, roughness: 0.9, flatShading: true });
      const body = new THREE.Mesh(new THREE.BoxGeometry(1.15, 0.95, 1.85), bearMat);
      body.position.y = 0.78;
      const head = new THREE.Mesh(new THREE.BoxGeometry(0.75, 0.65, 0.75), bearMat);
      head.position.set(0, 1.05, 1.15);
      g.add(body, head);
      selR = 1.3;
      hpY = 2.1;
    } else if (kind === 6) {
      // ATTACK PATROL HELICOPTER BOSS!
      const heliMat = new THREE.MeshStandardMaterial({ color: 0x1e293b, metalness: 0.7, roughness: 0.35, flatShading: true });
      const fuse = new THREE.Mesh(new THREE.BoxGeometry(2.1, 1.6, 5.8), heliMat);
      fuse.position.y = 1.2;
      const tail = new THREE.Mesh(new THREE.BoxGeometry(0.55, 0.65, 4.8), heliMat);
      tail.position.set(0, 1.5, -4.6);
      const wing = new THREE.Mesh(new THREE.BoxGeometry(5.6, 0.3, 1.3), new THREE.MeshStandardMaterial({ color: 0x991b1b, flatShading: true }));
      wing.position.set(0, 1.1, 0.3);
      rotor = new THREE.Group();
      rotor.position.set(0, 2.35, 0.2);
      const rb1 = new THREE.Mesh(new THREE.BoxGeometry(9.6, 0.12, 0.4), darkMat);
      const rb2 = new THREE.Mesh(new THREE.BoxGeometry(0.4, 0.12, 9.6), darkMat);
      rotor.add(rb1, rb2);
      // Iconic menacing RED SEARCHLIGHT CONE shining onto the ground!
      const cone = new THREE.Mesh(
        new THREE.ConeGeometry(6.5, 14.0, 16, 1, true),
        new THREE.MeshBasicMaterial({
          color: 0xef4444,
          transparent: true,
          opacity: 0.16,
          side: THREE.DoubleSide,
          depthWrite: false,
        })
      );
      cone.position.set(0, -6.5, 2.2);
      g.add(fuse, tail, wing, rotor, cone);
      selR = 3.6;
      hpY = 3.6;
      hpW = 3.2;
    } else if (kind === 7) {
      // BRADLEY APC TANK BOSS!
      const oliveMat = new THREE.MeshStandardMaterial({ color: 0x3f6212, roughness: 0.7, metalness: 0.35, flatShading: true });
      const hull = new THREE.Mesh(new THREE.BoxGeometry(2.8, 1.35, 4.4), oliveMat);
      hull.position.y = 1.05;
      const turret = new THREE.Mesh(new THREE.BoxGeometry(1.75, 0.9, 1.9), oliveMat);
      turret.position.set(0, 2.1, -0.2);
      const cannon = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.2, 2.8, 6), darkMat);
      cannon.rotation.x = Math.PI / 2;
      cannon.position.set(0, 2.15, 1.8);
      const redEye = new THREE.Mesh(new THREE.BoxGeometry(0.45, 0.22, 0.2), new THREE.MeshBasicMaterial({ color: 0xef4444 }));
      redEye.position.set(0, 2.35, 0.8);
      g.add(hull, turret, cannon, redEye);
      selR = 2.8;
      hpY = 3.6;
      hpW = 2.8;
    } else {
      // DB GRUB AMBUSH BANDIT
      const hood = new THREE.Mesh(new THREE.CylinderGeometry(0.42, 0.5, 1.35, 6), darkMat);
      hood.position.y = 0.72;
      const head = new THREE.Mesh(new THREE.DodecahedronGeometry(0.36, 0), new THREE.MeshStandardMaterial({ color: 0x991b1b, flatShading: true }));
      head.position.y = 1.6;
      g.add(hood, head);
      selR = 1.2;
      hpY = 2.4;
    }

    g.traverse((c) => {
      if (c.isMesh && !c.material.transparent) {
        c.castShadow = true;
        c.receiveShadow = true;
      }
    });

    const selRing = new THREE.Mesh(
      new THREE.RingGeometry(selR, selR + 0.35, 24),
      new THREE.MeshBasicMaterial({ color: 0x38bdf8, side: THREE.DoubleSide })
    );
    selRing.rotation.x = -Math.PI / 2;
    selRing.position.y = 0.1;
    selRing.visible = false;
    g.add(selRing);

    const hpPivot = new THREE.Group();
    hpPivot.position.y = hpY;
    const hpBg = new THREE.Mesh(
      new THREE.PlaneGeometry(hpW + 0.12, 0.26),
      new THREE.MeshBasicMaterial({ color: 0x0f172a, side: THREE.DoubleSide })
    );
    const hpFill = new THREE.Mesh(
      new THREE.PlaneGeometry(hpW, 0.18),
      new THREE.MeshBasicMaterial({ color: 0x22c55e, side: THREE.DoubleSide })
    );
    hpFill.position.z = 0.02;
    hpPivot.add(hpBg, hpFill);
    g.add(hpPivot);

    g.userData = { selRing, hpPivot, hpBg, hpFill, hpHalfW: hpW * 0.5, rotor };
    return g;
  }

  createUnitMesh(faction) {
    const g = new THREE.Group();
    const col = FACTION_COLORS[faction] || 0xffffff;

    // Torso
    const body = new THREE.Mesh(
      new THREE.CylinderGeometry(0.42, 0.48, 1.15, 7),
      new THREE.MeshStandardMaterial({ color: col, roughness: 0.65, flatShading: true })
    );
    body.position.y = 0.72;
    body.castShadow = true;
    g.add(body);

    // Head
    const head = new THREE.Mesh(
      new THREE.DodecahedronGeometry(0.36, 0),
      new THREE.MeshStandardMaterial({ color: 0xf1c27d, roughness: 0.75, flatShading: true })
    );
    head.position.y = 1.58;
    head.castShadow = true;
    g.add(head);

    // Road Sign Armor (Helmet + Shoulder Pads)
    const armor = new THREE.Group();
    const metalMat = new THREE.MeshStandardMaterial({
      color: 0xcbd5e1,
      metalness: 0.7,
      roughness: 0.35,
      flatShading: true,
    });
    const helm = new THREE.Mesh(new THREE.CylinderGeometry(0.42, 0.44, 0.28, 7), metalMat);
    helm.position.y = 1.76;
    armor.add(helm);
    const chest = new THREE.Mesh(new THREE.BoxGeometry(0.95, 0.6, 0.65), metalMat);
    chest.position.y = 0.9;
    armor.add(chest);
    armor.visible = false;
    g.add(armor);

    // Resource Backpack
    const pack = new THREE.Mesh(
      new THREE.BoxGeometry(0.55, 0.65, 0.35),
      new THREE.MeshStandardMaterial({ color: 0x92400e, roughness: 0.85, flatShading: true })
    );
    pack.position.set(0, 0.9, -0.45);
    pack.visible = false;
    g.add(pack);

    // Arm pivot + weapon meshes (0=Rock, 1=Bow, 2=Revolver, 3=SAR, 4=AK)
    const armPivot = new THREE.Group();
    armPivot.position.set(0.45, 1.0, 0.2);
    const gunMat = new THREE.MeshStandardMaterial({ color: 0x1e293b, metalness: 0.6, roughness: 0.4 });
    const woodMat = new THREE.MeshStandardMaterial({ color: 0x78350f, roughness: 0.8 });

    const rock = new THREE.Mesh(new THREE.DodecahedronGeometry(0.22, 0), new THREE.MeshStandardMaterial({ color: 0x9ca3af }));
    rock.position.set(0, 0, 0.25);

    const bow = new THREE.Mesh(new THREE.TorusGeometry(0.45, 0.05, 5, 10, Math.PI), woodMat);
    bow.rotation.y = Math.PI / 2;
    bow.position.set(0, 0, 0.35);

    const rev = new THREE.Mesh(new THREE.BoxGeometry(0.12, 0.16, 0.55), gunMat);
    rev.position.set(0, 0, 0.35);

    const sar = new THREE.Mesh(new THREE.BoxGeometry(0.14, 0.18, 0.95), gunMat);
    sar.position.set(0, 0, 0.5);

    const ak = new THREE.Group();
    const akBarrel = new THREE.Mesh(new THREE.BoxGeometry(0.14, 0.2, 1.15), gunMat);
    akBarrel.position.set(0, 0, 0.55);
    const akStock = new THREE.Mesh(new THREE.BoxGeometry(0.15, 0.22, 0.45), woodMat);
    akStock.position.set(0, -0.02, 0.05);
    ak.add(akBarrel, akStock);

    const weapons = [rock, bow, rev, sar, ak];
    weapons.forEach((w, idx) => {
      w.visible = idx === 0;
      armPivot.add(w);
    });
    g.add(armPivot);

    // Role floating indicator crystal
    const roleDot = new THREE.Mesh(
      new THREE.OctahedronGeometry(0.16, 0),
      new THREE.MeshBasicMaterial({ color: 0x94a3b8 })
    );
    roleDot.position.y = 2.15;
    g.add(roleDot);

    // Selection Ring
    const selRing = new THREE.Mesh(
      new THREE.RingGeometry(0.85, 1.15, 18),
      new THREE.MeshBasicMaterial({
        color: 0x38bdf8,
        side: THREE.DoubleSide,
        transparent: true,
        opacity: 0.9,
      })
    );
    selRing.rotation.x = -Math.PI / 2;
    selRing.position.y = 0.08;
    selRing.visible = false;
    g.add(selRing);

    // Billboard HP Bar
    const hpPivot = new THREE.Group();
    hpPivot.position.y = 2.55;
    const hpBg = new THREE.Mesh(
      new THREE.PlaneGeometry(1.36, 0.2),
      new THREE.MeshBasicMaterial({ color: 0x0f172a, side: THREE.DoubleSide })
    );
    const hpFill = new THREE.Mesh(
      new THREE.PlaneGeometry(1.3, 0.14),
      new THREE.MeshBasicMaterial({ color: 0x22c55e, side: THREE.DoubleSide })
    );
    hpFill.position.z = 0.02;
    hpPivot.add(hpBg, hpFill);
    g.add(hpPivot);

    g.userData = { selRing, armor, pack, armPivot, weapons, roleDot, hpPivot, hpBg, hpFill };
    return g;
  }

  syncBuildings(buf, selectedSet) {
    const stride = 11;
    const seen = new Set();
    this.latestBuildings = [];

    for (let i = 0; i < buf.length; i += stride) {
      const id = buf[i] | 0;
      const faction = buf[i + 1] | 0;
      const kind = buf[i + 2] | 0;
      const tier = buf[i + 3] | 0;
      const x = buf[i + 4];
      const y = buf[i + 5];
      const z = buf[i + 6];
      const hpRatio = buf[i + 7];
      const decaying = buf[i + 8] > 0.5;
      const radius = buf[i + 9];
      const buildProg = buf[i + 10];
      const building = buildProg < 0.999;

      seen.add(id);
      this.latestBuildings.push({ id, faction, kind, x, y, z, radius });

      let mesh = this.buildingMeshes.get(id);
      if (!mesh || mesh.userData.tier !== tier) {
        if (mesh) this.scene.remove(mesh);
        mesh = this.createBuildingMesh(kind, faction, tier, false);
        mesh.userData.tier = tier;
        this.buildingMeshes.set(id, mesh);
        this.scene.add(mesh);
      }

      mesh.position.set(x, y, z);
      if (building) {
        const sXZ = 0.84 + 0.16 * buildProg;
        const sY = 0.20 + 0.80 * buildProg;
        mesh.scale.set(sXZ, sY, sXZ);
      } else {
        mesh.scale.set(1, 1, 1);
      }

      const sel = selectedSet.has(id);
      if (mesh.userData.selRing) {
        mesh.userData.selRing.visible = sel;
      }

      // HP / Construction Progress Bar
      const showHp = sel || building || hpRatio < 0.99 || decaying;
      if (mesh.userData.hpBg) {
        mesh.userData.hpBg.visible = showHp;
        mesh.userData.hpFill.visible = showHp;
        if (showHp) {
          const ratio = building ? Math.max(0.04, buildProg) : hpRatio;
          mesh.userData.hpFill.scale.x = Math.max(0.02, ratio);
          mesh.userData.hpFill.position.x = -(1.0 - ratio) * (kind === 0 ? 1.525 : 1.1);
          mesh.userData.hpFill.material.color.setHex(
            building ? 0xf59e0b : decaying ? 0xf97316 : hpRatio > 0.5 ? 0x22c55e : 0xef4444
          );
          mesh.userData.hpPivot.lookAt(this.camera.position);
        }
      }
    }

    for (const [id, mesh] of this.buildingMeshes.entries()) {
      if (!seen.has(id)) {
        this.scene.remove(mesh);
        this.buildingMeshes.delete(id);
      }
    }
  }

  createBuildingMesh(kind, faction, tier, isGhost) {
    const g = new THREE.Group();
    const fCol = FACTION_COLORS[faction] || 0x2dd4bf;
    const tCol = TIER_COLORS[Math.min(tier, 2)] || TIER_COLORS[0];

    const mainMat = new THREE.MeshStandardMaterial({
      color: tCol,
      roughness: tier === 2 ? 0.42 : 0.85,
      metalness: tier === 2 ? 0.55 : 0.08,
      flatShading: true,
    });
    const accentMat = new THREE.MeshStandardMaterial({
      color: fCol,
      emissive: fCol,
      emissiveIntensity: 0.35,
      roughness: 0.4,
      flatShading: true,
    });

    if (kind === 0) {
      // 5-Stage Evolving Rust Base! (tier = 0..4 = BaseStage)
      this.buildRustBaseGeometry(g, tier, fCol, accentMat);
    } else if (kind === 2) {
      // WatchTower
      const base = new THREE.Mesh(new THREE.CylinderGeometry(1.2, 1.65, 3.8, 6), mainMat);
      base.position.y = 1.9;
      const deck = new THREE.Mesh(new THREE.BoxGeometry(2.6, 0.55, 2.6), mainMat);
      deck.position.y = 4.0;
      const roof = new THREE.Mesh(new THREE.ConeGeometry(2.1, 1.3, 4), accentMat);
      roof.position.y = 5.1;
      roof.rotation.y = Math.PI / 4;
      g.add(base, deck, roof);
    } else if (kind === 3) {
      // Sleeping Bag + warm ember campfire
      const bag = new THREE.Mesh(new THREE.BoxGeometry(1.3, 0.32, 2.3), accentMat);
      bag.position.y = 0.18;
      const pillow = new THREE.Mesh(
        new THREE.BoxGeometry(1.1, 0.35, 0.55),
        new THREE.MeshStandardMaterial({ color: 0xe2e8f0, roughness: 0.9 })
      );
      pillow.position.set(0, 0.3, -0.8);
      const fire = new THREE.Mesh(
        new THREE.ConeGeometry(0.35, 0.6, 5),
        new THREE.MeshBasicMaterial({ color: 0xf97316 })
      );
      fire.position.set(1.05, 0.35, 0.3);
      g.add(bag, pillow, fire);
    } else if (kind === 4 || kind === 5) {
      // Workbench T1 / T2
      const isT2 = kind === 5;
      const benchMat = new THREE.MeshStandardMaterial({
        color: isT2 ? 0x334155 : 0x7c4a26,
        metalness: isT2 ? 0.6 : 0.15,
        roughness: 0.6,
        flatShading: true,
      });
      const table = new THREE.Mesh(new THREE.BoxGeometry(2.7, 1.3, 1.8), benchMat);
      table.position.y = 0.65;
      const lamp = new THREE.Mesh(
        new THREE.BoxGeometry(0.65, 0.65, 0.65),
        new THREE.MeshBasicMaterial({ color: isT2 ? 0x38bdf8 : 0xfbbf24 })
      );
      lamp.position.set(0, 1.8, 0);
      const trim = new THREE.Mesh(new THREE.BoxGeometry(2.8, 0.25, 1.9), accentMat);
      trim.position.y = 1.35;
      g.add(table, trim, lamp);
    } else if (kind === 6) {
      // SAM SITE Anti-Air Missile Launcher!
      const steelMat = new THREE.MeshStandardMaterial({ color: 0x334155, metalness: 0.7, roughness: 0.4, flatShading: true });
      const podMat = new THREE.MeshStandardMaterial({ color: 0x475569, metalness: 0.65, roughness: 0.45, flatShading: true });
      const tipMat = new THREE.MeshBasicMaterial({ color: 0xef4444 });
      const base = new THREE.Mesh(new THREE.CylinderGeometry(1.4, 1.8, 1.0, 6), steelMat);
      base.position.y = 0.5;
      const mount = new THREE.Mesh(new THREE.BoxGeometry(1.5, 1.2, 1.5), steelMat);
      mount.position.y = 1.5;
      const podL = new THREE.Mesh(new THREE.BoxGeometry(0.65, 0.85, 2.2), podMat);
      podL.position.set(-0.95, 2.2, 0);
      podL.rotation.x = -0.45;
      const podR = podL.clone();
      podR.position.x = 0.95;
      const tipL = new THREE.Mesh(new THREE.SphereGeometry(0.28, 6, 6), tipMat);
      tipL.position.set(-0.95, 2.65, 0.95);
      const tipR = tipL.clone();
      tipR.position.x = 0.95;
      const radar = new THREE.Mesh(new THREE.CylinderGeometry(0.9, 0.2, 0.35, 8), accentMat);
      radar.position.set(0, 2.6, -0.4);
      radar.rotation.x = 0.6;
      g.add(base, mount, podL, podR, tipL, tipR, radar);
    } else if (kind === 7) {
      // RUST AUTO-TURRET (Tripod + Twin-Barrel Gun Housing + Red Laser Sensor!)
      const steelMat = new THREE.MeshStandardMaterial({ color: 0x334155, metalness: 0.72, roughness: 0.38, flatShading: true });
      const darkMat = new THREE.MeshStandardMaterial({ color: 0x0f172a, metalness: 0.75, roughness: 0.35, flatShading: true });
      const laserMat = new THREE.MeshBasicMaterial({ color: 0xef4444 });
      // 3 angled tripod legs
      for (let i = 0; i < 3; i++) {
        const a = (i / 3) * Math.PI * 2;
        const leg = new THREE.Mesh(new THREE.CylinderGeometry(0.12, 0.16, 1.9, 5), darkMat);
        leg.position.set(Math.cos(a) * 0.65, 0.85, Math.sin(a) * 0.65);
        leg.rotation.z = Math.cos(a) * 0.35;
        leg.rotation.x = -Math.sin(a) * 0.35;
        g.add(leg);
      }
      const hub = new THREE.Mesh(new THREE.CylinderGeometry(0.55, 0.65, 0.5, 6), steelMat);
      hub.position.y = 1.65;
      const head = new THREE.Mesh(new THREE.BoxGeometry(1.15, 0.85, 1.45), steelMat);
      head.position.set(0, 2.25, 0);
      const stripe = new THREE.Mesh(new THREE.BoxGeometry(1.22, 0.22, 1.0), accentMat);
      stripe.position.set(0, 2.48, -0.1);
      const barrel = new THREE.Mesh(new THREE.CylinderGeometry(0.11, 0.13, 1.6, 6), darkMat);
      barrel.rotation.x = Math.PI / 2;
      barrel.position.set(0, 2.22, 1.15);
      const sensor = new THREE.Mesh(new THREE.SphereGeometry(0.22, 8, 8), laserMat);
      sensor.position.set(0.32, 2.45, 0.76);
      g.add(hub, head, stripe, barrel, sensor);
    }

    g.traverse((c) => {
      if (c.isMesh && !isGhost) {
        c.castShadow = true;
        c.receiveShadow = true;
      }
    });

    if (!isGhost) {
      const selR = kind === 0 ? (tier >= 3 ? 4.4 : 3.4) : 2.1;
      const selRing = new THREE.Mesh(
        new THREE.RingGeometry(selR, selR + 0.4, 28),
        new THREE.MeshBasicMaterial({ color: 0x38bdf8, side: THREE.DoubleSide })
      );
      selRing.rotation.x = -Math.PI / 2;
      selRing.position.y = 0.12;
      selRing.visible = false;
      g.add(selRing);

      const hpY = kind === 0 ? (tier >= 4 ? 9.4 : tier >= 2 ? 7.6 : 5.2) : kind === 2 ? 6.2 : 4.2;
      const hpPivot = new THREE.Group();
      hpPivot.position.y = hpY;
      const hpBg = new THREE.Mesh(
        new THREE.PlaneGeometry(kind === 0 ? 3.2 : 2.3, 0.3),
        new THREE.MeshBasicMaterial({ color: 0x0f172a, side: THREE.DoubleSide })
      );
      const hpFill = new THREE.Mesh(
        new THREE.PlaneGeometry(kind === 0 ? 3.05 : 2.2, 0.2),
        new THREE.MeshBasicMaterial({ color: 0x22c55e, side: THREE.DoubleSide })
      );
      hpFill.position.z = 0.02;
      hpPivot.add(hpBg, hpFill);
      g.add(hpPivot);

      g.userData = { selRing, hpPivot, hpBg, hpFill };
    }

    return g;
  }

  buildRustBaseGeometry(g, stage, fCol, accentMat) {
    const woodMat = new THREE.MeshStandardMaterial({
      color: 0x9c6b3b,
      roughness: 0.88,
      flatShading: true,
    });
    const darkWoodMat = new THREE.MeshStandardMaterial({
      color: 0x6b4423,
      roughness: 0.9,
      flatShading: true,
    });
    const stoneMat = new THREE.MeshStandardMaterial({
      color: 0x94a3b8,
      roughness: 0.88,
      metalness: 0.06,
      flatShading: true,
    });
    const darkStoneMat = new THREE.MeshStandardMaterial({
      color: 0x64748b,
      roughness: 0.85,
      flatShading: true,
    });
    const metalMat = new THREE.MeshStandardMaterial({
      color: 0x334155,
      roughness: 0.42,
      metalness: 0.65,
      flatShading: true,
    });
    const steelMat = new THREE.MeshStandardMaterial({
      color: 0x1e293b,
      roughness: 0.38,
      metalness: 0.78,
      flatShading: true,
    });
    const lanternMat = new THREE.MeshBasicMaterial({ color: 0xfbbf24 });

    if (stage === 0) {
      // STAGE 0: Classic Rust Wood 2x1 Starter + Airlock!
      const found = new THREE.Mesh(new THREE.BoxGeometry(5.0, 0.55, 2.9), darkWoodMat);
      found.position.y = 0.28;
      const body = new THREE.Mesh(new THREE.BoxGeometry(4.5, 2.0, 2.5), woodMat);
      body.position.y = 1.5;
      const roof = new THREE.Mesh(new THREE.BoxGeometry(4.8, 0.28, 2.8), darkWoodMat);
      roof.position.y = 2.6;
      // Airlock porch + wooden door
      const airlock = new THREE.Mesh(new THREE.BoxGeometry(1.4, 1.9, 1.45), woodMat);
      airlock.position.set(2.45, 1.45, 0.25);
      const door = new THREE.Mesh(new THREE.BoxGeometry(0.18, 1.5, 0.85), steelMat);
      door.position.set(3.16, 1.25, 0.25);
      // Warm lantern + clan flag pole
      const lantern = new THREE.Mesh(new THREE.BoxGeometry(0.28, 0.35, 0.28), lanternMat);
      lantern.position.set(3.2, 2.15, -0.35);
      const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.08, 0.08, 2.2, 5), darkWoodMat);
      pole.position.set(-1.7, 3.6, -0.8);
      const flag = new THREE.Mesh(new THREE.BoxGeometry(1.25, 0.65, 0.1), accentMat);
      flag.position.set(-1.1, 4.3, -0.8);
      g.add(found, body, roof, airlock, door, lantern, pole, flag);
      return;
    }

    // STAGE 1+: Core Material upgrades from Stone (Stage 1-3) to Sheet Metal / Armored (Stage 4)
    const coreMat = stage >= 4 ? metalMat : stoneMat;
    const trimMat = stage >= 4 ? steelMat : darkStoneMat;

    // 2x2 Expanded Core + Foundation
    const found = new THREE.Mesh(new THREE.BoxGeometry(5.6, 0.6, 5.6), trimMat);
    found.position.y = 0.3;
    const core = new THREE.Mesh(new THREE.BoxGeometry(4.8, 2.35, 4.8), coreMat);
    core.position.y = 1.75;
    g.add(found, core);

    // 4 Triangular Honeycomb Flanks around the 2x2 (unmistakable Rust honeycomb!)
    for (let i = 0; i < 4; i++) {
      const a = (i * Math.PI) / 2;
      const wedge = new THREE.Mesh(new THREE.CylinderGeometry(1.65, 1.75, 2.25, 3), coreMat);
      wedge.position.set(Math.cos(a) * 2.85, 1.7, Math.sin(a) * 2.85);
      wedge.rotation.y = -a + Math.PI / 6;
      g.add(wedge);
    }

    // Armored Airlock Door
    const door = new THREE.Mesh(new THREE.BoxGeometry(0.24, 1.65, 1.05), steelMat);
    door.position.set(3.75, 1.4, 0);
    g.add(door);

    if (stage === 1) {
      // Stage 1 Rooftop + Hatch + Clan Flag
      const roof = new THREE.Mesh(new THREE.BoxGeometry(5.1, 0.3, 5.1), trimMat);
      roof.position.y = 3.05;
      const hatch = new THREE.Mesh(new THREE.BoxGeometry(1.4, 0.65, 1.4), steelMat);
      hatch.position.set(0.6, 3.45, 0.5);
      const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.1, 0.1, 2.4, 5), steelMat);
      pole.position.set(-1.8, 4.2, -1.8);
      const flag = new THREE.Mesh(new THREE.BoxGeometry(1.45, 0.75, 0.12), accentMat);
      flag.position.set(-1.1, 5.0, -1.8);
      g.add(roof, hatch, pole, flag);
      return;
    }

    // STAGE 2+: 2nd-Story Shooting Floor + Embrasure Windows + Roof Peaks!
    const shootFloor = new THREE.Mesh(new THREE.BoxGeometry(5.8, 1.85, 5.8), coreMat);
    shootFloor.position.y = 3.85;
    g.add(shootFloor);

    // Dark Horizontal Embrasure Shooting Slits on all 4 walls
    const slitMat = new THREE.MeshBasicMaterial({ color: stage >= 4 ? fCol : 0x0f172a });
    for (let i = 0; i < 4; i++) {
      const a = (i * Math.PI) / 2;
      const slit = new THREE.Mesh(new THREE.BoxGeometry(0.16, 0.45, 3.8), slitMat);
      slit.position.set(Math.cos(a) * 2.95, 3.95, Math.sin(a) * 2.95);
      slit.rotation.y = a;
      g.add(slit);
    }

    // Roof Deck + 4 Iconic Rust Roof Peak Shields / Crenellations!
    const roofDeck = new THREE.Mesh(new THREE.BoxGeometry(6.1, 0.32, 6.1), trimMat);
    roofDeck.position.y = 4.9;
    g.add(roofDeck);

    for (let i = 0; i < 4; i++) {
      const a = (i * Math.PI) / 2;
      // Angled shooting peak walls around the roof
      const peak = new THREE.Mesh(new THREE.BoxGeometry(0.35, 1.15, 4.2), trimMat);
      peak.position.set(Math.cos(a) * 2.75, 5.55, Math.sin(a) * 2.75);
      peak.rotation.y = a;
      g.add(peak);

      // Corner roof peak pillar
      const cornerA = a + Math.PI / 4;
      const pillar = new THREE.Mesh(new THREE.BoxGeometry(0.85, 1.45, 0.85), coreMat);
      pillar.position.set(Math.cos(cornerA) * 3.7, 5.7, Math.sin(cornerA) * 3.7);
      g.add(pillar);
    }

    // Central Roof Access Tower + Beacon
    const cupola = new THREE.Mesh(new THREE.BoxGeometry(2.2, 1.4, 2.2), stage >= 4 ? steelMat : coreMat);
    cupola.position.y = 5.7;
    const roofBeacon = new THREE.Mesh(new THREE.OctahedronGeometry(0.55, 0), accentMat);
    roofBeacon.position.y = stage >= 4 ? 8.3 : 7.0;
    g.add(cupola, roofBeacon);

    if (stage >= 4) {
      // Stage 4 Armored 3rd-Floor Command Crown
      const crown = new THREE.Mesh(new THREE.BoxGeometry(3.4, 1.25, 3.4), metalMat);
      crown.position.y = 6.75;
      const crownTrim = new THREE.Mesh(new THREE.BoxGeometry(3.6, 0.25, 3.6), accentMat);
      crownTrim.position.y = 7.4;
      g.add(crown, crownTrim);
    }

    if (stage >= 3) {
      // STAGE 3 & 4: Authentic Octagonal HIGH EXTERNAL COMPOUND WALLS + BARBED WIRE + 2 GATEHOUSES!
      const compRadius = 8.6;
      const segCount = 8;
      const wallMat = stage >= 4 ? darkStoneMat : stoneMat;
      const wireMat = new THREE.MeshStandardMaterial({
        color: 0x1e293b,
        metalness: 0.85,
        roughness: 0.3,
      });

      for (let i = 0; i < segCount; i++) {
        const a = (i / segCount) * Math.PI * 2;
        const wx = Math.cos(a) * compRadius;
        const wz = Math.sin(a) * compRadius;
        const segGroup = new THREE.Group();
        segGroup.position.set(wx, 0, wz);
        segGroup.rotation.y = -a + Math.PI / 2;

        // Open Gatehouses on sides 0 (+X) and 4 (-X) so units march cleanly through!
        if (i === 0 || i === 4) {
          const pLeft = new THREE.Mesh(new THREE.BoxGeometry(1.1, 3.6, 1.1), trimMat);
          pLeft.position.set(-2.5, 1.8, 0);
          const pRight = new THREE.Mesh(new THREE.BoxGeometry(1.1, 3.6, 1.1), trimMat);
          pRight.position.set(2.5, 1.8, 0);
          const lintel = new THREE.Mesh(new THREE.BoxGeometry(6.3, 0.85, 1.25), stage >= 4 ? metalMat : darkWoodMat);
          lintel.position.set(0, 3.65, 0);
          const gateBanner = new THREE.Mesh(new THREE.BoxGeometry(2.4, 0.4, 1.35), accentMat);
          gateBanner.position.set(0, 3.65, 0);
          const gateLamp = new THREE.Mesh(new THREE.BoxGeometry(0.45, 0.35, 0.45), lanternMat);
          gateLamp.position.set(0, 4.25, 0);
          segGroup.add(pLeft, pRight, lintel, gateBanner, gateLamp);
        } else {
          // Authentic Slanted High-External Stone Compound Wall Panel + Barbed Wire Crown
          const wallBody = new THREE.Mesh(new THREE.BoxGeometry(6.7, 2.95, 0.95), wallMat);
          wallBody.position.y = 1.48;
          const buttressL = new THREE.Mesh(new THREE.BoxGeometry(0.85, 3.05, 1.35), trimMat);
          buttressL.position.set(-2.9, 1.52, 0);
          const buttressR = new THREE.Mesh(new THREE.BoxGeometry(0.85, 3.05, 1.35), trimMat);
          buttressR.position.set(2.9, 1.52, 0);
          // Barbed wire top bar + razor coils
          const wireBar = new THREE.Mesh(new THREE.BoxGeometry(6.8, 0.22, 0.25), wireMat);
          wireBar.position.y = 3.2;
          segGroup.add(wallBody, buttressL, buttressR, wireBar);
          for (let s = -2; s <= 2; s++) {
            const spike = new THREE.Mesh(new THREE.OctahedronGeometry(0.24, 0), wireMat);
            spike.position.set(s * 1.3, 3.35, 0);
            segGroup.add(spike);
          }
        }
        g.add(segGroup);
      }

      // Stage 4: 4 Corner Compound Peak Turret Towers!
      if (stage >= 4) {
        for (let c = 0; c < 4; c++) {
          const ca = (c * Math.PI) / 2 + Math.PI / 4;
          const tx = Math.cos(ca) * (compRadius + 0.4);
          const tz = Math.sin(ca) * (compRadius + 0.4);
          const tShaft = new THREE.Mesh(new THREE.BoxGeometry(1.85, 4.6, 1.85), metalMat);
          tShaft.position.set(tx, 2.3, tz);
          const tTop = new THREE.Mesh(new THREE.BoxGeometry(2.35, 0.95, 2.35), steelMat);
          tTop.position.set(tx, 4.85, tz);
          const tGlow = new THREE.Mesh(new THREE.BoxGeometry(2.45, 0.24, 2.45), accentMat);
          tGlow.position.set(tx, 5.1, tz);
          g.add(tShaft, tTop, tGlow);
        }
      }
    }
  }

  syncNodes(buf) {
    const stride = 7;
    const seen = new Set();
    this.latestNodes = [];

    for (let i = 0; i < buf.length; i += stride) {
      const id = buf[i] | 0;
      const kind = buf[i + 1] | 0;
      const x = buf[i + 2];
      const y = buf[i + 3];
      const z = buf[i + 4];
      const scale = buf[i + 5];
      const amtRatio = buf[i + 6];

      seen.add(id);
      this.latestNodes.push({ id, kind, x, y, z });

      let mesh = this.nodeMeshes.get(id);
      if (!mesh) {
        mesh = this.createNodeMesh(kind, id);
        this.nodeMeshes.set(id, mesh);
        this.scene.add(mesh);
      }
      mesh.position.set(x, y, z);
      const s = scale * (0.6 + amtRatio * 0.4);
      mesh.scale.setScalar(s);
    }

    for (const [id, mesh] of this.nodeMeshes.entries()) {
      if (!seen.has(id)) {
        this.scene.remove(mesh);
        this.nodeMeshes.delete(id);
      }
    }
  }

  createNodeMesh(kind, seed) {
    const g = new THREE.Group();
    if (kind === 0) {
      // Stylized Pine Tree
      const trunk = new THREE.Mesh(
        new THREE.CylinderGeometry(0.24, 0.35, 1.5, 5),
        new THREE.MeshStandardMaterial({ color: 0x6b4423, roughness: 0.9, flatShading: true })
      );
      trunk.position.y = 0.75;
      const leafMat = new THREE.MeshStandardMaterial({
        color: seed % 2 === 0 ? 0x2d6a3e : 0x357a44,
        roughness: 0.85,
        flatShading: true,
      });
      const c1 = new THREE.Mesh(new THREE.ConeGeometry(1.55, 2.3, 6), leafMat);
      c1.position.y = 2.1;
      const c2 = new THREE.Mesh(new THREE.ConeGeometry(1.2, 2.0, 6), leafMat);
      c2.position.y = 3.3;
      const c3 = new THREE.Mesh(new THREE.ConeGeometry(0.75, 1.5, 6), leafMat);
      c3.position.y = 4.35;
      g.add(trunk, c1, c2, c3);
    } else if (kind === 1) {
      // Faceted Stone Boulder
      const mat = new THREE.MeshStandardMaterial({ color: 0x9ca3af, roughness: 0.9, flatShading: true });
      const b1 = new THREE.Mesh(new THREE.DodecahedronGeometry(1.2, 0), mat);
      b1.position.y = 0.75;
      b1.scale.set(1.15, 0.85, 1.0);
      const b2 = new THREE.Mesh(new THREE.DodecahedronGeometry(0.7, 0), mat);
      b2.position.set(0.85, 0.45, 0.4);
      g.add(b1, b2);
    } else if (kind === 2) {
      // Metal Ore Boulder with metallic copper/iron glint
      const base = new THREE.Mesh(
        new THREE.DodecahedronGeometry(1.15, 0),
        new THREE.MeshStandardMaterial({ color: 0x4b5563, roughness: 0.7, metalness: 0.4, flatShading: true })
      );
      base.position.y = 0.75;
      const vein = new THREE.Mesh(
        new THREE.OctahedronGeometry(0.65, 0),
        new THREE.MeshStandardMaterial({ color: 0xd97706, metalness: 0.8, roughness: 0.25, flatShading: true })
      );
      vein.position.set(0.45, 1.15, 0.25);
      g.add(base, vein);
    } else {
      // Scrap Pile: Rust-style oil barrel + glowing orange salvage crate!
      const barrel = new THREE.Mesh(
        new THREE.CylinderGeometry(0.55, 0.55, 1.4, 8),
        new THREE.MeshStandardMaterial({ color: 0x1d4ed8, roughness: 0.55, metalness: 0.45, flatShading: true })
      );
      barrel.position.set(-0.45, 0.7, 0);
      const crate = new THREE.Mesh(
        new THREE.BoxGeometry(1.05, 0.95, 1.05),
        new THREE.MeshStandardMaterial({
          color: 0xea580c,
          emissive: 0x9a3412,
          emissiveIntensity: 0.35,
          roughness: 0.6,
          flatShading: true,
        })
      );
      crate.position.set(0.45, 0.48, 0.3);
      crate.rotation.y = 0.4;
      g.add(barrel, crate);
    }

    g.rotation.y = (seed * 1.7) % (Math.PI * 2);
    g.traverse((c) => {
      if (c.isMesh) {
        c.castShadow = true;
        c.receiveShadow = true;
      }
    });
    return g;
  }

  syncLoot(buf) {
    const stride = 6;
    const seen = new Set();
    this.latestLoot = [];

    for (let i = 0; i < buf.length; i += stride) {
      const id = buf[i] | 0;
      const x = buf[i + 1];
      const y = buf[i + 2];
      const z = buf[i + 3];
      const isAirdrop = buf[i + 4] > 0.5;
      seen.add(id);
      this.latestLoot.push({ id, x, y, z, isAirdrop });

      let mesh = this.lootMeshes.get(id);
      if (!mesh) {
        mesh = this.createLootMesh(isAirdrop);
        this.lootMeshes.set(id, mesh);
        this.scene.add(mesh);
      }
      mesh.position.set(x, y + Math.sin(this.animTime * 3.5 + id) * 0.14, z);
      mesh.rotation.y = this.animTime * (isAirdrop ? 0.6 : 1.1);
    }

    for (const [id, mesh] of this.lootMeshes.entries()) {
      if (!seen.has(id)) {
        this.scene.remove(mesh);
        this.lootMeshes.delete(id);
      }
    }
  }

  createLootMesh(isAirdrop) {
    const g = new THREE.Group();
    if (isAirdrop) {
      const crate = new THREE.Mesh(
        new THREE.BoxGeometry(1.9, 1.5, 1.9),
        new THREE.MeshStandardMaterial({
          color: 0x4d7c0f,
          emissive: 0x3f6212,
          emissiveIntensity: 0.3,
          roughness: 0.65,
          flatShading: true,
        })
      );
      crate.position.y = 0.85;
      crate.castShadow = true;
      const beam = new THREE.Mesh(
        new THREE.CylinderGeometry(0.28, 0.9, 26, 8, 1, true),
        new THREE.MeshBasicMaterial({
          color: 0xfacc15,
          transparent: true,
          opacity: 0.28,
          side: THREE.DoubleSide,
          depthWrite: false,
        })
      );
      beam.position.y = 13.5;
      g.add(crate, beam);
    } else {
      const bag = new THREE.Mesh(
        new THREE.DodecahedronGeometry(0.6, 0),
        new THREE.MeshStandardMaterial({
          color: 0xd97706,
          emissive: 0x92400e,
          emissiveIntensity: 0.45,
          roughness: 0.6,
          flatShading: true,
        })
      );
      bag.position.y = 0.55;
      bag.scale.set(1.2, 0.8, 0.9);
      const glow = new THREE.Mesh(
        new THREE.RingGeometry(0.7, 1.0, 14),
        new THREE.MeshBasicMaterial({ color: 0xfde047, side: THREE.DoubleSide, transparent: true, opacity: 0.7 })
      );
      glow.rotation.x = -Math.PI / 2;
      glow.position.y = 0.08;
      g.add(bag, glow);
    }
    return g;
  }

  syncProjectiles(buf) {
    const stride = 7;
    const seen = new Set();
    for (let i = 0; i < buf.length; i += stride) {
      const id = buf[i] | 0;
      const kind = buf[i + 1] | 0;
      const x = buf[i + 2];
      const y = buf[i + 3];
      const z = buf[i + 4];
      const vx = buf[i + 5];
      const vz = buf[i + 6];
      seen.add(id);

      let mesh = this.projMeshes.get(id);
      if (!mesh) {
        const col =
          kind === 4
            ? 0xff3b30
            : kind === 5
            ? 0xf97316
            : kind === 3
            ? 0xef4444
            : kind === 0
            ? 0xfef08a
            : 0xfbbf24;
        const geo =
          kind === 4
            ? new THREE.BoxGeometry(0.32, 0.32, 1.6)
            : kind === 5
            ? new THREE.DodecahedronGeometry(0.45, 0)
            : kind === 3
            ? new THREE.BoxGeometry(0.45, 0.35, 0.45)
            : new THREE.BoxGeometry(0.14, 0.14, kind === 0 ? 1.1 : 0.8);
        mesh = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: col }));
        this.projMeshes.set(id, mesh);
        this.scene.add(mesh);
      }
      mesh.position.set(x, y, z);
      mesh.rotation.y = Math.atan2(vx, vz);
    }
    for (const [id, mesh] of this.projMeshes.entries()) {
      if (!seen.has(id)) {
        this.scene.remove(mesh);
        this.projMeshes.delete(id);
      }
    }
  }

  syncTerritories(buf) {
    const stride = 5;
    const count = buf.length / stride;
    while (this.territoryMeshes.length < count) {
      const ring = new THREE.Mesh(
        new THREE.RingGeometry(0.96, 1.0, 48),
        new THREE.MeshBasicMaterial({
          color: 0x2dd4bf,
          side: THREE.DoubleSide,
          transparent: true,
          opacity: 0.45,
          depthWrite: false,
        })
      );
      ring.rotation.x = -Math.PI / 2;
      this.scene.add(ring);
      this.territoryMeshes.push(ring);
    }
    for (let idx = 0; idx < this.territoryMeshes.length; idx++) {
      const m = this.territoryMeshes[idx];
      if (idx < count) {
        const off = idx * stride;
        const faction = buf[off] | 0;
        const x = buf[off + 1];
        const y = buf[off + 2];
        const z = buf[off + 3];
        const r = buf[off + 4];
        m.visible = true;
        m.position.set(x, y + 0.35, z);
        m.scale.setScalar(r);
        m.material.color.setHex(FACTION_COLORS[faction] || 0x2dd4bf);
      } else {
        m.visible = false;
      }
    }
  }

  syncRadZones(buf) {
    const stride = 4;
    const count = buf ? buf.length / stride : 0;
    while (this.radZoneMeshes.length < count) {
      const grp = new THREE.Group();
      const dome = new THREE.Mesh(
        new THREE.SphereGeometry(1.0, 18, 12, 0, Math.PI * 2, 0, Math.PI * 0.5),
        new THREE.MeshBasicMaterial({
          color: 0x22c55e,
          transparent: true,
          opacity: 0.16,
          side: THREE.DoubleSide,
          depthWrite: false,
        })
      );
      const ring = new THREE.Mesh(
        new THREE.RingGeometry(0.95, 1.0, 36),
        new THREE.MeshBasicMaterial({
          color: 0x4ade80,
          side: THREE.DoubleSide,
          transparent: true,
          opacity: 0.65,
          depthWrite: false,
        })
      );
      ring.rotation.x = -Math.PI / 2;
      ring.position.y = 0.2;
      grp.add(dome, ring);
      this.scene.add(grp);
      this.radZoneMeshes.push(grp);
    }
    for (let idx = 0; idx < this.radZoneMeshes.length; idx++) {
      const m = this.radZoneMeshes[idx];
      if (idx < count) {
        const off = idx * stride;
        const x = buf[off];
        const y = buf[off + 1];
        const z = buf[off + 2];
        const r = buf[off + 3];
        m.visible = true;
        m.position.set(x, y, z);
        const pulse = 1.0 + Math.sin(this.animTime * 4.0) * 0.03;
        m.scale.set(r * pulse, r * 0.55, r * pulse);
      } else {
        m.visible = false;
      }
    }
  }

  processFx(buf) {
    const stride = 6;
    for (let i = 0; i < buf.length; i += stride) {
      const kind = buf[i] | 0;
      const x = buf[i + 1];
      const y = buf[i + 2];
      const z = buf[i + 3];
      const val = buf[i + 4] | 0;
      const hint = buf[i + 5] | 0;

      // Only play spatial SFX if near camera target (except Airdrop/Explosion which are island-wide!)
      const distToCam = Math.hypot(x - this.camTarget.x, z - this.camTarget.z);
      const audible = distToCam < 85;

      if (kind === 0) {
        // Chop wood
        this.spawnBurst(x, y + 1.2, z, 0xb45309, 5, 3.5);
        if (audible) soundEngine.chop();
        if (val > 0 && distToCam < 65) this.spawnPopup(x, y + 2.4, z, `+${val} Wood`, "#a3e635");
      } else if (kind === 1) {
        // Mine stone/metal/scrap
        const cols = [0xa3e635, 0xcbd5e1, 0xf59e0b, 0xfb923c];
        const labels = ["Wood", "Stone", "Metal", "Scrap"];
        this.spawnBurst(x, y + 1.0, z, cols[hint] || 0xcbd5e1, 6, 4.2);
        if (audible) soundEngine.mine();
        if (val > 0 && distToCam < 65) {
          this.spawnPopup(x, y + 2.2, z, `+${val} ${labels[hint] || ""}`, hint === 3 ? "#fb923c" : "#e2e8f0");
        }
      } else if (kind === 2) {
        // Muzzle
        this.spawnBurst(x, y + 1.4, z, 0xfef08a, 3, 2.5);
        if (audible) soundEngine.muzzle(val);
      } else if (kind === 3) {
        // Hit
        this.spawnBurst(x, y + 1.2, z, 0xef4444, 5, 4.5);
      } else if (kind === 4) {
        // Explosion (Satchel / Building razed!)
        this.spawnBurst(x, y + 1.5, z, 0xf97316, 20, 12.0);
        this.spawnBurst(x, y + 1.8, z, 0xfef08a, 10, 8.0);
        this.spawnChevron(x, y + 0.3, z, 0xf97316, 5.5);
        soundEngine.explosion();
        this.spawnPopup(x, y + 3.8, z, "BOOM!", "#f97316");
      } else if (kind === 5) {
        // Build
        this.spawnBurst(x, y + 1.0, z, 0x38bdf8, 8, 5.0);
        if (audible) soundEngine.build();
      } else if (kind === 6) {
        // Upgrade
        this.spawnBurst(x, y + 1.8, z, 0x4ade80, 12, 6.0);
        if (audible) soundEngine.upgrade();
      } else if (kind === 7) {
        // Airdrop land
        this.spawnChevron(x, y + 0.4, z, 0xfacc15, 9.0);
        soundEngine.airdrop();
        this.spawnPopup(x, y + 4.5, z, "AIRDROP!", "#facc15");
      } else if (kind === 8) {
        // Loot pickup
        this.spawnBurst(x, y + 1.4, z, 0xfacc15, 8, 4.5);
        if (audible) soundEngine.pickup();
        if (val > 0 && distToCam < 70) this.spawnPopup(x, y + 2.6, z, `+${val} Loot`, "#facc15");
      } else if (kind === 9) {
        // Unit Death
        this.spawnBurst(x, y + 1.2, z, 0xdc2626, 12, 6.0);
      } else if (kind === 10) {
        // Missile Launch (SAM / Patrol Heli / Bradley)
        this.spawnBurst(x, y + 2.5, z, 0xf97316, 10, 6.5);
        if (audible) soundEngine.missile();
      } else if (kind === 11) {
        // Patrol Helicopter Alert!
        soundEngine.heliAlert();
        this.spawnChevron(x, y + 0.4, z, 0xef4444, 12.0);
        this.spawnPopup(x, y + 8.0, z, "PATROL HELI!", "#ef4444");
      } else if (kind === 12) {
        // Clan Doctrine Unlock!
        soundEngine.perkUnlock();
        this.spawnBurst(x, y + 3.0, z, 0x38bdf8, 16, 8.0);
        this.spawnPopup(x, y + 5.0, z, "DOCTRINE READY!", "#38bdf8");
      } else if (kind === 13) {
        // Armored Car Roadkill!
        this.spawnBurst(x, y + 1.0, z, 0xef4444, 14, 7.5);
        if (audible) soundEngine.roadkill();
        this.spawnPopup(x, y + 2.6, z, "ROADKILL!", "#ef4444");
      }
    }
  }

  spawnBurst(x, y, z, color, count, speed) {
    if (this.particles.length > 180) return;
    const mat = new THREE.MeshBasicMaterial({ color });
    const geo = new THREE.BoxGeometry(0.24, 0.24, 0.24);
    for (let i = 0; i < count; i++) {
      const m = new THREE.Mesh(geo, mat);
      m.position.set(x, y, z);
      const a = Math.random() * Math.PI * 2;
      const spd = (0.35 + Math.random() * 0.65) * speed;
      this.scene.add(m);
      this.particles.push({
        mesh: m,
        vx: Math.cos(a) * spd,
        vy: 2.5 + Math.random() * speed * 0.6,
        vz: Math.sin(a) * spd,
        life: 0.45 + Math.random() * 0.35,
      });
    }
  }

  spawnChevron(x, y, z, color = 0x22c55e, maxScale = 2.4) {
    const ring = new THREE.Mesh(
      new THREE.RingGeometry(0.55, 0.85, 18),
      new THREE.MeshBasicMaterial({
        color,
        side: THREE.DoubleSide,
        transparent: true,
        opacity: 0.95,
      })
    );
    ring.rotation.x = -Math.PI / 2;
    ring.position.set(x, y + 0.15, z);
    this.scene.add(ring);
    this.chevrons.push({ mesh: ring, life: 0.45, maxLife: 0.45, maxScale });
  }

  spawnPopup(x, y, z, text, color) {
    if (!this.popupLayer || this.popups.length > 18) return;
    const el = document.createElement("div");
    el.className = "world-popup";
    el.textContent = text;
    el.style.color = color;
    this.popupLayer.appendChild(el);
    this.popups.push({ el, pos: new THREE.Vector3(x, y, z), life: 1.05, maxLife: 1.05 });
  }

  updateTransientFx(dt) {
    // Particles
    for (let i = this.particles.length - 1; i >= 0; i--) {
      const p = this.particles[i];
      p.life -= dt;
      if (p.life <= 0) {
        this.scene.remove(p.mesh);
        this.particles.splice(i, 1);
      } else {
        p.vy -= 14.0 * dt;
        p.mesh.position.x += p.vx * dt;
        p.mesh.position.y += p.vy * dt;
        p.mesh.position.z += p.vz * dt;
        p.mesh.scale.setScalar(Math.max(0.05, p.life * 1.6));
      }
    }

    // Ground chevrons
    for (let i = this.chevrons.length - 1; i >= 0; i--) {
      const c = this.chevrons[i];
      c.life -= dt;
      if (c.life <= 0) {
        this.scene.remove(c.mesh);
        c.mesh.geometry.dispose();
        c.mesh.material.dispose();
        this.chevrons.splice(i, 1);
      } else {
        const t = 1.0 - c.life / c.maxLife;
        c.mesh.scale.setScalar(0.5 + t * c.maxScale);
        c.mesh.material.opacity = 1.0 - t;
      }
    }

    // 3D-projected floating popups
    const w = window.innerWidth;
    const h = window.innerHeight;
    for (let i = this.popups.length - 1; i >= 0; i--) {
      const pop = this.popups[i];
      pop.life -= dt;
      pop.pos.y += dt * 1.9;
      if (pop.life <= 0) {
        pop.el.remove();
        this.popups.splice(i, 1);
      } else {
        const proj = pop.pos.clone().project(this.camera);
        if (proj.z < 1) {
          const sx = (proj.x * 0.5 + 0.5) * w;
          const sy = (-proj.y * 0.5 + 0.5) * h;
          pop.el.style.transform = `translate(${sx}px, ${sy}px) translate(-50%, -50%)`;
          pop.el.style.opacity = String(Math.min(1, pop.life * 2.0));
        } else {
          pop.el.style.opacity = "0";
        }
      }
    }
  }

  // ---- RTS INPUT & RAYCASTING ----

  raycastGround(clientX, clientY) {
    if (!this.terrainMesh) return null;
    const rect = this.canvas.getBoundingClientRect();
    this.mouseNdc.x = ((clientX - rect.left) / rect.width) * 2 - 1;
    this.mouseNdc.y = -((clientY - rect.top) / rect.height) * 2 + 1;
    this.raycaster.setFromCamera(this.mouseNdc, this.camera);
    const hits = this.raycaster.intersectObject(this.terrainMesh, false);
    if (hits.length > 0) return hits[0].point;
    return null;
  }

  findEntityNearWorld(pt, clientX = null, clientY = null) {
    // First check screen-space click on airborne aircraft/bosses so clicking directly on a Heli/Balloon hits cleanly!
    if (clientX !== null && clientY !== null) {
      let bestAir = null;
      let bestAirD = 42;
      for (const u of this.latestUnits) {
        if (u.unitKind === 3 || u.unitKind === 4 || u.unitKind === 6) {
          const scr = this.projectToScreen(u.x, u.y + 1.5, u.z);
          if (scr.visible) {
            const sd = Math.hypot(scr.x - clientX, scr.y - clientY);
            if (sd < bestAirD) {
              bestAirD = sd;
              bestAir = { type: "unit", id: u.id, faction: u.faction };
            }
          }
        }
      }
      if (bestAir) return bestAir;
    }

    let best = null;
    let bestD = 3.6;

    for (const u of this.latestUnits) {
      const hitR = u.unitKind === 6 ? 5.5 : u.unitKind >= 1 ? 4.0 : 3.2;
      const d = Math.hypot(u.x - pt.x, u.z - pt.z);
      if (d < hitR && d < bestD + 2.0) {
        bestD = d;
        best = { type: "unit", id: u.id, faction: u.faction };
      }
    }
    if (best) return best;

    for (const bag of this.latestLoot) {
      const d = Math.hypot(bag.x - pt.x, bag.z - pt.z);
      if (d < (bag.isAirdrop ? 4.2 : 3.0)) {
        return { type: "loot", id: bag.id, faction: 255 };
      }
    }

    for (const b of this.latestBuildings) {
      const d = Math.hypot(b.x - pt.x, b.z - pt.z);
      if (d < b.radius + 1.4) {
        return { type: "building", id: b.id, faction: b.faction };
      }
    }

    for (const n of this.latestNodes) {
      const d = Math.hypot(n.x - pt.x, n.z - pt.z);
      if (d < 2.6) {
        return { type: "node", id: n.id, faction: 255 };
      }
    }
    return null;
  }

  projectToScreen(x, y, z) {
    const v = new THREE.Vector3(x, y, z).project(this.camera);
    return {
      x: (v.x * 0.5 + 0.5) * window.innerWidth,
      y: (-v.y * 0.5 + 0.5) * window.innerHeight,
      visible: v.z < 1,
    };
  }

  setupInputListeners() {
    window.addEventListener("keydown", (e) => {
      if (e.target && (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA")) return;
      this.keys.add(e.code);
    });
    window.addEventListener("keyup", (e) => {
      this.keys.delete(e.code);
    });

    this.canvas.addEventListener("contextmenu", (e) => e.preventDefault());

    this.canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      this.camDist = THREE.MathUtils.clamp(this.camDist + e.deltaY * 0.045, 18, 105);
    }, { passive: false });

    this.canvas.addEventListener("mousedown", (e) => {
      soundEngine.unlock();
      if (e.button === 1) {
        this.isOrbiting = true;
        this.lastMouse = { x: e.clientX, y: e.clientY };
        return;
      }
      if (e.button === 0) {
        if (this.buildGhostKind >= 0) {
          const pt = this.raycastGround(e.clientX, e.clientY);
          if (pt && this.callbacks.onBuildClick) {
            this.callbacks.onBuildClick(pt.x, pt.z, e.shiftKey);
          }
          return;
        }
        this.isDraggingBox = true;
        this.dragAdditive = e.shiftKey || e.ctrlKey || e.metaKey;
        this.dragStart = { x: e.clientX, y: e.clientY };
        this.dragEnd = { x: e.clientX, y: e.clientY };
      } else if (e.button === 2) {
        if (this.buildGhostKind >= 0) {
          if (this.callbacks.onCancelMode) this.callbacks.onCancelMode();
          return;
        }
        const pt = this.raycastGround(e.clientX, e.clientY);
        if (!pt) return;
        const hit = this.findEntityNearWorld(pt, e.clientX, e.clientY);
        soundEngine.click();
        const isHostile = hit && hit.faction !== 0 && (hit.type === "unit" || hit.type === "building");
        this.spawnChevron(pt.x, pt.y, pt.z, isHostile ? 0xef4444 : 0x22c55e, 2.2);
        if (this.callbacks.onRightClick) {
          this.callbacks.onRightClick(
            pt.x,
            pt.z,
            hit ? hit.type : "ground",
            hit ? hit.id : 0,
            hit ? hit.faction : 255
          );
        }
      }
    });

    window.addEventListener("mousemove", (e) => {
      if (this.isOrbiting) {
        const dx = e.clientX - this.lastMouse.x;
        const dy = e.clientY - this.lastMouse.y;
        this.camYaw -= dx * 0.007;
        this.camPitch = THREE.MathUtils.clamp(this.camPitch + dy * 0.005, 0.45, 1.38);
        this.lastMouse = { x: e.clientX, y: e.clientY };
        return;
      }

      if (this.buildGhostKind >= 0) {
        const pt = this.raycastGround(e.clientX, e.clientY);
        if (pt) {
          this.buildGhostPos.copy(pt);
          if (this.callbacks.onBuildHover) {
            this.callbacks.onBuildHover(pt.x, pt.z);
          }
        }
      }

      if (this.isDraggingBox && this.marqueeEl) {
        this.dragEnd = { x: e.clientX, y: e.clientY };
        const dist = Math.hypot(this.dragEnd.x - this.dragStart.x, this.dragEnd.y - this.dragStart.y);
        if (dist > 6) {
          const x = Math.min(this.dragStart.x, this.dragEnd.x);
          const y = Math.min(this.dragStart.y, this.dragEnd.y);
          const w = Math.abs(this.dragEnd.x - this.dragStart.x);
          const h = Math.abs(this.dragEnd.y - this.dragStart.y);
          this.marqueeEl.style.display = "block";
          this.marqueeEl.style.left = `${x}px`;
          this.marqueeEl.style.top = `${y}px`;
          this.marqueeEl.style.width = `${w}px`;
          this.marqueeEl.style.height = `${h}px`;
        }
      }
    });

    window.addEventListener("mouseup", (e) => {
      if (e.button === 1) {
        this.isOrbiting = false;
        return;
      }
      if (e.button === 0 && this.isDraggingBox) {
        this.isDraggingBox = false;
        const additive = this.dragAdditive || e.shiftKey || e.ctrlKey || e.metaKey;
        this.dragAdditive = false;
        if (this.marqueeEl) this.marqueeEl.style.display = "none";

        const dist = Math.hypot(this.dragEnd.x - this.dragStart.x, this.dragEnd.y - this.dragStart.y);
        if (dist > 8) {
          // Box select all Player units inside screen rectangle
          const minX = Math.min(this.dragStart.x, this.dragEnd.x);
          const maxX = Math.max(this.dragStart.x, this.dragEnd.x);
          const minY = Math.min(this.dragStart.y, this.dragEnd.y);
          const maxY = Math.max(this.dragStart.y, this.dragEnd.y);
          const picked = [];
          for (const u of this.latestUnits) {
            if (u.faction !== 0) continue;
            const scr = this.projectToScreen(u.x, u.y + 1.0, u.z);
            if (scr.visible && scr.x >= minX && scr.x <= maxX && scr.y >= minY && scr.y <= maxY) {
              picked.push(u.id);
            }
          }
          if (this.callbacks.onBoxSelect) {
            this.callbacks.onBoxSelect(new Uint32Array(picked), additive);
          }
        } else {
          // Single click pick
          const pt = this.raycastGround(e.clientX, e.clientY);
          if (pt && this.callbacks.onSingleSelect) {
            const hit = this.findEntityNearWorld(pt, e.clientX, e.clientY);
            this.callbacks.onSingleSelect(
              hit ? hit.type : "none",
              hit ? hit.id : 0,
              hit ? hit.faction : 255,
              additive
            );
          }
        }
      }
    });
  }
}

export const islandRenderer = new IslandRenderer();
window.IslandRenderer = islandRenderer;
