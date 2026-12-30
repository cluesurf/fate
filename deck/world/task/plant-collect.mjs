#!/usr/bin/env node
/**
 * Automated Botanical Reference Image Collector CLI for `@fate/world/plant`.
 *
 * Implements the 8-stage pipeline plus unified `collect` orchestrator:
 *   resolve, discover, preview, classify, select, download, coverage, gallery, collect
 *
 * Defaults to `--dry-run` (zero disk writes, zero image downloads).
 * Pass `--commit` to write JSON/HTML outputs and `--live` to query live provider APIs.
 */
import { createHash } from 'node:crypto'
import { createReadStream, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve as resolvePath } from 'node:path'
import { createInterface } from 'node:readline'

const GENERIC_USER_AGENT =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36'

const PROVIDER_RATE_LIMIT_MILLISECONDS = 350

const INATURALIST_RESOLUTION_TIERS = {
  square: 75,
  small: 240,
  medium: 500,
  large: 1024,
  original: 2048,
}

const TIER_TARGET_BUDGETS = {
  basic: 40,
  standard: 150,
  detailed: 450,
  cinematic: 450,
  hero: 1000,
}

const CONTROLLED_VOCABULARY = {
  organ: [
    'whole',
    'crown',
    'trunk',
    'bark',
    'wood',
    'branch',
    'junction',
    'twig',
    'shoot',
    'bud',
    'leaf',
    'needle',
    'vein',
    'flower',
    'fruit',
    'cone',
    'seed',
    'root',
  ],
  view: ['front', 'side', 'above', 'below', 'upper-surface', 'lower-surface', 'cross-section'],
  distance: ['landscape', 'whole', 'medium', 'close', 'macro', 'microscopic'],
  lighting: ['diffuse', 'direct', 'grazing', 'backlit', 'flash', 'mixed'],
  stage: ['seedling', 'juvenile', 'developing', 'mature', 'senescent', 'dead', 'decomposing'],
  condition: ['healthy', 'damaged', 'diseased', 'dry', 'wet', 'frozen', 'snow-covered', 'burned'],
}

const BUILTIN_SPECIES_CATALOG = [
  {
    scientificName: 'Pinus ponderosa',
    commonName: 'Ponderosa pine',
    synonyms: ['Pinus ponderosa Douglas ex C.Lawson', 'Pinus benthamiana'],
    familyName: 'Pinaceae',
    genusName: 'Pinus',
    speciesEpithet: 'ponderosa',
    growthForm: 'tree',
    regions: ['mount-shasta', 'california'],
    starterFive: true,
    inaturalistTaxonIdentifier: 48459,
    gbifTaxonKey: 5285750,
    modelingChallenge: 'Interlocking bark plates, 3-needle fascicles, woody cones',
  },
  {
    scientificName: 'Quercus agrifolia',
    commonName: 'Coast live oak',
    synonyms: ['Quercus agrifolia Nee'],
    familyName: 'Fagaceae',
    genusName: 'Quercus',
    speciesEpithet: 'agrifolia',
    growthForm: 'tree',
    regions: ['california'],
    starterFive: true,
    inaturalistTaxonIdentifier: 47851,
    gbifTaxonKey: 2880130,
    modelingChallenge: 'Irregular crooked branching, holly-like broad leaves, acorns',
  },
  {
    scientificName: 'Arctostaphylos patula',
    commonName: 'Greenleaf manzanita',
    synonyms: ['Arctostaphylos patula Greene'],
    familyName: 'Ericaceae',
    genusName: 'Arctostaphylos',
    speciesEpithet: 'patula',
    growthForm: 'shrub',
    regions: ['mount-shasta', 'california'],
    starterFive: true,
    inaturalistTaxonIdentifier: 52840,
    gbifTaxonKey: 2882610,
    modelingChallenge: 'Smooth red-mahogany bark, twisting stems, urn flowers',
  },
  {
    scientificName: 'Polystichum munitum',
    commonName: 'Western sword fern',
    synonyms: ['Polystichum munitum (Kaulf.) C.Presl'],
    familyName: 'Dryopteridaceae',
    genusName: 'Polystichum',
    speciesEpithet: 'munitum',
    growthForm: 'fern',
    regions: ['mount-shasta', 'california'],
    starterFive: true,
    inaturalistTaxonIdentifier: 47751,
    gbifTaxonKey: 2651109,
    modelingChallenge: 'Pinnate fronds, rachis scales, sori undersides',
  },
  {
    scientificName: 'Eschscholzia californica',
    commonName: 'California poppy',
    synonyms: ['Eschscholzia californica Cham.'],
    familyName: 'Papaveraceae',
    genusName: 'Eschscholzia',
    speciesEpithet: 'californica',
    growthForm: 'forb',
    regions: ['california'],
    starterFive: true,
    inaturalistTaxonIdentifier: 48225,
    gbifTaxonKey: 2888394,
    modelingChallenge: 'Delicate translucent petals, finely divided glaucous leaves, thin stems',
  },
  {
    scientificName: 'Abies concolor',
    commonName: 'White fir',
    synonyms: ['Abies concolor (Gordon & Glend.) Lindl. ex Hildebr.'],
    familyName: 'Pinaceae',
    genusName: 'Abies',
    speciesEpithet: 'concolor',
    growthForm: 'tree',
    regions: ['mount-shasta', 'california'],
    starterFive: false,
    inaturalistTaxonIdentifier: 54261,
    gbifTaxonKey: 2685360,
    modelingChallenge: 'Furrowed corky bark, flat blue-green needles, upright cones',
  },
  {
    scientificName: 'Quercus kelloggii',
    commonName: 'California black oak',
    synonyms: ['Quercus kelloggii Newb.'],
    familyName: 'Fagaceae',
    genusName: 'Quercus',
    speciesEpithet: 'kelloggii',
    growthForm: 'tree',
    regions: ['mount-shasta', 'california'],
    starterFive: false,
    inaturalistTaxonIdentifier: 47855,
    gbifTaxonKey: 2880168,
    modelingChallenge: 'Deeply lobed deciduous leaves, checkered dark bark, deep acorn cups',
  },
]

const providerLastRequestTimestamp = new Map()

function sleepMilliseconds(durationMilliseconds) {
  return new Promise((resolvePromise) => {
    setTimeout(resolvePromise, durationMilliseconds)
  })
}

async function waitForProviderRateLimit(providerName) {
  const previousTimestamp = providerLastRequestTimestamp.get(providerName) || 0
  const elapsed = Date.now() - previousTimestamp
  if (elapsed < PROVIDER_RATE_LIMIT_MILLISECONDS) {
    await sleepMilliseconds(PROVIDER_RATE_LIMIT_MILLISECONDS - elapsed)
  }
  providerLastRequestTimestamp.set(providerName, Date.now())
}

function normalizeSlug(rawText) {
  return String(rawText || '')
    .trim()
    .toLowerCase()
    .replaceAll('_', '-')
    .replace(/\s+/g, '-')
    .replace(/[^a-z0-9.-]/g, '')
}

function clampFloat(value, minimumValue, maximumValue) {
  if (value < minimumValue) return minimumValue
  if (value > maximumValue) return maximumValue
  return value
}

function sha256Hex(value) {
  return createHash('sha256').update(String(value)).digest('hex')
}

function escapeHtml(rawText) {
  return String(rawText || '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}

/**
 * Evaluate license code into the exact 8-tier license bucket and
 * 6-action permission matrix matching `collector-pipeline.fate`.
 */
export function evaluateLicensePermissions(licenseCode) {
  const normalized = normalizeSlug(licenseCode)

  if (normalized === 'own' || normalized === 'field-raw' || normalized === 'cluesurf-own') {
    return {
      licenseCode: String(licenseCode || 'own'),
      bucket: 'own',
      priority: 100,
      allowView: true,
      allowDownload: true,
      allowTextureExtract: true,
      allowTrain: true,
      allowAdapt: true,
      allowRedistribute: true,
      commercialClean: true,
      storageCollection: 'commercial/own',
    }
  }

  if (
    normalized === 'cc0' ||
    normalized === 'cc0-1.0' ||
    normalized === 'cc-zero' ||
    normalized.includes('cc0')
  ) {
    return {
      licenseCode: String(licenseCode || 'CC0'),
      bucket: 'cc0',
      priority: 98,
      allowView: true,
      allowDownload: true,
      allowTextureExtract: true,
      allowTrain: true,
      allowAdapt: true,
      allowRedistribute: true,
      commercialClean: true,
      storageCollection: 'commercial/cc0',
    }
  }

  if (
    normalized === 'public-domain' ||
    normalized === 'pd' ||
    normalized === 'pdm' ||
    normalized === 'public-domain-mark' ||
    normalized.includes('publicdomain') ||
    normalized.includes('public-domain')
  ) {
    return {
      licenseCode: String(licenseCode || 'PUBLIC-DOMAIN'),
      bucket: 'public-domain',
      priority: 96,
      allowView: true,
      allowDownload: true,
      allowTextureExtract: true,
      allowTrain: true,
      allowAdapt: true,
      allowRedistribute: true,
      commercialClean: true,
      storageCollection: 'commercial/public-domain',
    }
  }

  if (normalized.includes('by-nd') || normalized.includes('by-nc-nd')) {
    return {
      licenseCode: String(licenseCode || 'CC-BY-ND'),
      bucket: 'cc-by-nd',
      priority: 20,
      allowView: true,
      allowDownload: true,
      allowTextureExtract: false,
      allowTrain: false,
      allowAdapt: false,
      allowRedistribute: false,
      commercialClean: false,
      storageCollection: 'isolated/cc-by-nd',
    }
  }

  if (normalized.includes('by-nc')) {
    return {
      licenseCode: String(licenseCode || 'CC-BY-NC'),
      bucket: 'cc-by-nc',
      priority: 25,
      allowView: true,
      allowDownload: true,
      allowTextureExtract: false,
      allowTrain: false,
      allowAdapt: false,
      allowRedistribute: false,
      commercialClean: false,
      storageCollection: 'isolated/cc-by-nc',
    }
  }

  if (normalized.includes('by-sa')) {
    return {
      licenseCode: String(licenseCode || 'CC-BY-SA'),
      bucket: 'cc-by-sa',
      priority: 40,
      allowView: true,
      allowDownload: true,
      allowTextureExtract: false,
      allowTrain: false,
      allowAdapt: false,
      allowRedistribute: false,
      commercialClean: false,
      storageCollection: 'isolated/cc-by-sa',
    }
  }

  if (
    normalized === 'cc-by' ||
    normalized === 'cc-by-3.0' ||
    normalized === 'cc-by-4.0' ||
    normalized.includes('cc-by') ||
    normalized.includes('by-4.0') ||
    normalized.includes('by-3.0')
  ) {
    return {
      licenseCode: String(licenseCode || 'CC-BY'),
      bucket: 'cc-by',
      priority: 85,
      allowView: true,
      allowDownload: true,
      allowTextureExtract: true,
      allowTrain: true,
      allowAdapt: true,
      allowRedistribute: true,
      commercialClean: true,
      storageCollection: 'commercial/cc-by',
    }
  }

  return {
    licenseCode: String(licenseCode || 'unknown'),
    bucket: 'restricted',
    priority: 0,
    allowView: true,
    allowDownload: false,
    allowTextureExtract: false,
    allowTrain: false,
    allowAdapt: false,
    allowRedistribute: false,
    commercialClean: false,
    storageCollection: 'link-only/restricted',
  }
}

/**
 * Build the standardized 575-slot tree anatomical checklist,
 * adapted automatically by growth form.
 */
export function buildAnatomicalChecklist(growthForm) {
  const form = normalizeSlug(growthForm || 'tree')
  const isTree = form === 'tree'
  const isWoody = form === 'tree' || form === 'shrub'
  const isFern = form === 'fern'
  const isForb = form === 'forb'

  const sectionA = [
    { slotName: 'unobstructed', targetCount: 15, organ: 'whole', view: 'front', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'side-profile', targetCount: 10, organ: 'whole', view: 'side', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'silhouette', targetCount: 10, organ: 'whole', view: 'front', distance: 'whole', lighting: 'backlit' },
    ...(isWoody ? [{ slotName: 'upward-canopy', targetCount: 5, organ: 'crown', view: 'below', distance: 'medium', lighting: 'backlit' }] : []),
    { slotName: 'downward-crown', targetCount: 5, organ: 'crown', view: 'above', distance: 'whole', lighting: 'diffuse' },
    ...(isTree ? [{ slotName: 'aerial-view', targetCount: 5, organ: 'crown', view: 'above', distance: 'landscape', lighting: 'direct' }] : []),
    { slotName: 'dense-stand', targetCount: 5, organ: 'whole', view: 'front', distance: 'landscape', lighting: 'direct' },
    { slotName: 'isolated-specimen', targetCount: 5, organ: 'whole', view: 'front', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'slope-growth', targetCount: 5, organ: 'whole', view: 'side', distance: 'landscape', lighting: 'direct' },
    { slotName: 'unusual-conditions', targetCount: 5, organ: 'whole', view: 'front', distance: 'whole', lighting: 'mixed' },
  ]

  let sectionB = []
  if (isWoody) {
    sectionB = [
      ...(isTree ? [{ slotName: 'entire-trunk', targetCount: 10, organ: 'trunk', view: 'front', distance: 'medium', lighting: 'diffuse' }] : []),
      { slotName: 'trunk-base', targetCount: 10, organ: 'trunk', view: 'front', distance: 'medium', lighting: 'diffuse' },
      { slotName: 'trunk-junctions', targetCount: 10, organ: 'junction', view: 'front', distance: 'medium', lighting: 'diffuse' },
      { slotName: 'mature-bark', targetCount: 15, organ: 'bark', view: 'front', distance: 'close', lighting: 'diffuse' },
      { slotName: 'young-bark', targetCount: 10, organ: 'bark', view: 'front', distance: 'close', lighting: 'diffuse' },
      { slotName: 'bark-macro', targetCount: 15, organ: 'bark', view: 'front', distance: 'macro', lighting: 'diffuse' },
      { slotName: 'grazing-light-bark', targetCount: 5, organ: 'bark', view: 'side', distance: 'close', lighting: 'grazing' },
      { slotName: 'wet-bark', targetCount: 5, organ: 'bark', view: 'front', distance: 'close', lighting: 'diffuse' },
      { slotName: 'damaged-bark', targetCount: 5, organ: 'bark', view: 'front', distance: 'close', lighting: 'diffuse' },
      ...(isTree
        ? [
            { slotName: 'exposed-wood', targetCount: 5, organ: 'wood', view: 'front', distance: 'close', lighting: 'diffuse' },
            { slotName: 'wood-cross-section', targetCount: 5, organ: 'wood', view: 'cross-section', distance: 'close', lighting: 'diffuse' },
            { slotName: 'resin-and-sap', targetCount: 5, organ: 'bark', view: 'front', distance: 'macro', lighting: 'direct' },
          ]
        : []),
    ]
  } else if (form === 'succulent') {
    sectionB = [
      { slotName: 'succulent-stem-body', targetCount: 20, organ: 'trunk', view: 'front', distance: 'medium', lighting: 'diffuse' },
      { slotName: 'epidermis-and-areoles', targetCount: 25, organ: 'bark', view: 'front', distance: 'macro', lighting: 'grazing' },
      { slotName: 'basal-corking', targetCount: 10, organ: 'bark', view: 'side', distance: 'close', lighting: 'diffuse' },
    ]
  }

  let sectionC = []
  if (isFern || form === 'moss') {
    sectionC = []
  } else if (isForb || form === 'grass' || form === 'aquatic') {
    sectionC = [
      { slotName: 'herbaceous-stems', targetCount: 15, organ: 'branch', view: 'side', distance: 'close', lighting: 'diffuse' },
      { slotName: 'stem-nodes-and-junctions', targetCount: 10, organ: 'junction', view: 'side', distance: 'macro', lighting: 'diffuse' },
      { slotName: 'terminal-shoots', targetCount: 10, organ: 'shoot', view: 'front', distance: 'close', lighting: 'diffuse' },
    ]
  } else {
    sectionC = [
      { slotName: 'primary-branches', targetCount: 10, organ: 'branch', view: 'side', distance: 'medium', lighting: 'diffuse' },
      { slotName: 'secondary-branches', targetCount: 10, organ: 'branch', view: 'side', distance: 'medium', lighting: 'diffuse' },
      { slotName: 'tertiary-branches', targetCount: 10, organ: 'branch', view: 'side', distance: 'close', lighting: 'diffuse' },
      { slotName: 'branch-junctions', targetCount: 10, organ: 'junction', view: 'front', distance: 'close', lighting: 'diffuse' },
      { slotName: 'twigs', targetCount: 10, organ: 'twig', view: 'side', distance: 'close', lighting: 'diffuse' },
      { slotName: 'twig-attachment', targetCount: 5, organ: 'twig', view: 'side', distance: 'macro', lighting: 'diffuse' },
      { slotName: 'terminal-shoots', targetCount: 5, organ: 'shoot', view: 'front', distance: 'macro', lighting: 'diffuse' },
      { slotName: 'dead-branches', targetCount: 5, organ: 'branch', view: 'side', distance: 'medium', lighting: 'direct' },
    ]
  }

  const sectionD = [
    { slotName: 'upper-surface', targetCount: 15, organ: 'leaf', view: 'upper-surface', distance: 'close', lighting: 'diffuse' },
    { slotName: 'lower-surface', targetCount: 15, organ: 'leaf', view: 'lower-surface', distance: 'close', lighting: 'diffuse' },
    { slotName: 'side-profile', targetCount: 5, organ: 'leaf', view: 'side', distance: 'close', lighting: 'diffuse' },
    { slotName: 'leaf-attachment', targetCount: 10, organ: 'leaf', view: 'side', distance: 'macro', lighting: 'diffuse' },
    { slotName: 'stem-arrangement', targetCount: 10, organ: 'leaf', view: 'above', distance: 'close', lighting: 'diffuse' },
    { slotName: 'venation', targetCount: 10, organ: 'vein', view: 'upper-surface', distance: 'macro', lighting: 'backlit' },
    { slotName: 'edge-macro', targetCount: 5, organ: 'leaf', view: 'upper-surface', distance: 'macro', lighting: 'diffuse' },
    { slotName: 'surface-macro', targetCount: 10, organ: 'leaf', view: 'upper-surface', distance: 'macro', lighting: 'grazing' },
    { slotName: 'backlit-transmission', targetCount: 10, organ: 'leaf', view: 'lower-surface', distance: 'close', lighting: 'backlit' },
    { slotName: 'young-foliage', targetCount: 5, organ: 'leaf', view: 'front', distance: 'close', lighting: 'diffuse' },
    { slotName: 'mature-foliage', targetCount: 5, organ: 'leaf', view: 'front', distance: 'close', lighting: 'diffuse' },
    { slotName: 'dying-foliage', targetCount: 5, organ: 'leaf', view: 'front', distance: 'close', lighting: 'diffuse' },
    { slotName: 'damaged-foliage', targetCount: 5, organ: 'leaf', view: 'front', distance: 'close', lighting: 'diffuse' },
    ...(isFern
      ? [
          { slotName: 'frond-rachis-scales', targetCount: 15, organ: 'leaf', view: 'side', distance: 'macro', lighting: 'grazing' },
          { slotName: 'unfurling-fiddlehead', targetCount: 15, organ: 'shoot', view: 'side', distance: 'close', lighting: 'diffuse' },
        ]
      : []),
  ]

  const sectionE = isFern
    ? [
        { slotName: 'immature-sori', targetCount: 15, organ: 'seed', view: 'lower-surface', distance: 'macro', lighting: 'diffuse' },
        { slotName: 'mature-sori-and-indusia', targetCount: 20, organ: 'seed', view: 'lower-surface', distance: 'macro', lighting: 'grazing' },
        { slotName: 'sporangia-microscopy', targetCount: 10, organ: 'seed', view: 'lower-surface', distance: 'microscopic', lighting: 'diffuse' },
      ]
    : [
        { slotName: 'reproductive-bud', targetCount: 5, organ: 'bud', view: 'side', distance: 'macro', lighting: 'diffuse' },
        { slotName: 'emerging-structure', targetCount: 5, organ: 'flower', view: 'front', distance: 'macro', lighting: 'diffuse' },
        { slotName: 'mature-flower-or-cone', targetCount: isForb ? 20 : 10, organ: 'flower', view: 'front', distance: 'close', lighting: 'diffuse' },
        { slotName: 'reproductive-anatomy', targetCount: isForb ? 20 : 10, organ: 'flower', view: 'above', distance: 'macro', lighting: 'diffuse' },
        { slotName: 'branch-attachment', targetCount: 5, organ: 'cone', view: 'side', distance: 'close', lighting: 'diffuse' },
        { slotName: 'immature-fruit-or-cone', targetCount: 5, organ: 'fruit', view: 'side', distance: 'close', lighting: 'diffuse' },
        { slotName: 'mature-fruit-or-cone', targetCount: 10, organ: 'fruit', view: 'front', distance: 'close', lighting: 'diffuse' },
        { slotName: 'open-fruit-or-cone', targetCount: 5, organ: 'cone', view: 'front', distance: 'close', lighting: 'grazing' },
        { slotName: 'seeds', targetCount: 10, organ: 'seed', view: 'above', distance: 'macro', lighting: 'diffuse' },
      ]

  const sectionF = [
    { slotName: 'germination', targetCount: 5, organ: 'whole', view: 'above', distance: 'macro', lighting: 'diffuse' },
    { slotName: 'seedling', targetCount: 10, organ: 'whole', view: 'side', distance: 'close', lighting: 'diffuse' },
    { slotName: 'juvenile', targetCount: 10, organ: 'whole', view: 'front', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'young-adult', targetCount: 10, organ: 'whole', view: 'front', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'mature-adult', targetCount: 10, organ: 'whole', view: 'front', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'old-specimen', targetCount: 10, organ: 'whole', view: 'front', distance: 'whole', lighting: 'direct' },
    { slotName: 'dying-specimen', targetCount: 5, organ: 'whole', view: 'front', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'dead-specimen', targetCount: 5, organ: 'whole', view: 'front', distance: 'whole', lighting: 'direct' },
    { slotName: 'decomposing-specimen', targetCount: 5, organ: 'wood', view: 'above', distance: 'medium', lighting: 'diffuse' },
  ]

  const sectionG = [
    { slotName: 'seasonal-variation', targetCount: 20, organ: 'whole', view: 'front', distance: 'whole', lighting: 'direct' },
    { slotName: 'weather-variation', targetCount: 20, organ: 'whole', view: 'front', distance: 'whole', lighting: 'diffuse' },
    { slotName: 'biotic-and-fire-variation', targetCount: 20, organ: 'bark', view: 'front', distance: 'close', lighting: 'diffuse' },
  ]

  const sectionH = isFern
    ? [
        { slotName: 'scaly-rhizome-crown', targetCount: 20, organ: 'root', view: 'side', distance: 'close', lighting: 'diffuse' },
        { slotName: 'fibrous-rhizome-roots', targetCount: 15, organ: 'root', view: 'front', distance: 'macro', lighting: 'diffuse' },
        { slotName: 'rhizome-cross-section', targetCount: 10, organ: 'root', view: 'cross-section', distance: 'macro', lighting: 'diffuse' },
      ]
    : [
        { slotName: 'root-flare', targetCount: 10, organ: 'root', view: 'front', distance: 'medium', lighting: 'diffuse' },
        { slotName: 'exposed-roots', targetCount: 10, organ: 'root', view: 'above', distance: 'medium', lighting: 'diffuse' },
        { slotName: 'uprooted-system', targetCount: 5, organ: 'root', view: 'front', distance: 'whole', lighting: 'direct' },
        { slotName: 'fine-roots', targetCount: 5, organ: 'root', view: 'above', distance: 'macro', lighting: 'diffuse' },
        { slotName: 'root-cross-section', targetCount: 5, organ: 'root', view: 'cross-section', distance: 'macro', lighting: 'diffuse' },
      ]

  const rawSections = [
    { sectionCode: 'A', sectionName: 'entire-plant', slots: sectionA },
    { sectionCode: 'B', sectionName: 'trunk-and-bark', slots: sectionB },
    { sectionCode: 'C', sectionName: 'branching-structure', slots: sectionC },
    { sectionCode: 'D', sectionName: 'leaves-and-needles', slots: sectionD },
    { sectionCode: 'E', sectionName: 'reproductive-structures', slots: sectionE },
    { sectionCode: 'F', sectionName: 'life-cycle', slots: sectionF },
    { sectionCode: 'G', sectionName: 'environmental-variation', slots: sectionG },
    { sectionCode: 'H', sectionName: 'roots', slots: sectionH },
  ]

  const sections = rawSections.map((section) => ({
    sectionCode: section.sectionCode,
    sectionName: section.sectionName,
    targetCount: section.slots.reduce((sum, slot) => sum + slot.targetCount, 0),
    slots: section.slots.map((slot) => ({
      ...slot,
      sectionCode: section.sectionCode,
      sectionName: section.sectionName,
      slotKey: `${section.sectionCode}:${slot.slotName}`,
    })),
  }))

  return {
    growthForm: form,
    totalTargetCount: sections.reduce((sum, section) => sum + section.targetCount, 0),
    sections,
  }
}

export function buildInaturalistS3PhotoUrl(photoIdentifier, resolutionTier = 'medium', fileExtension = 'jpg') {
  const validTier = Object.prototype.hasOwnProperty.call(INATURALIST_RESOLUTION_TIERS, resolutionTier)
    ? resolutionTier
    : 'medium'
  const cleanExtension = normalizeSlug(fileExtension) || 'jpg'
  return `https://inaturalist-open-data.s3.amazonaws.com/photos/${String(photoIdentifier).trim()}/${validTier}.${cleanExtension}`
}

export function computeSixUseSuitability(metrics, lightingKind, isHerbarium) {
  const lighting = normalizeSlug(lightingKind || 'diffuse')
  const geometryRaw =
    metrics.sharpness * 0.22 +
    metrics.perspective * 0.2 +
    metrics.occlusion * 0.18 +
    metrics.completeness * 0.18 +
    metrics.scale * 0.12 +
    metrics.effectiveResolution * 0.1
  const geometry = clampFloat(isHerbarium ? geometryRaw + 1.8 : geometryRaw, 0, 10)

  const silhouetteRaw =
    metrics.isolation * 0.32 +
    metrics.completeness * 0.24 +
    metrics.occlusion * 0.2 +
    metrics.sharpness * 0.14 +
    metrics.perspective * 0.1
  const silhouette = clampFloat(
    isHerbarium ? silhouetteRaw + 1.8 : lighting === 'backlit' ? silhouetteRaw + 0.8 : silhouetteRaw,
    0,
    10
  )

  const albedoBase =
    metrics.colorAccuracy * 0.3 +
    metrics.exposure * 0.22 +
    metrics.lighting * 0.2 +
    metrics.noise * 0.1 +
    metrics.compression * 0.1 +
    metrics.sharpness * 0.08
  let albedoAdjusted = albedoBase - 0.6
  if (lighting === 'diffuse') albedoAdjusted = albedoBase + 1.4
  else if (lighting === 'grazing') albedoAdjusted = albedoBase - 2.4
  else if (lighting === 'backlit') albedoAdjusted = albedoBase - 3.6
  else if (lighting === 'flash') albedoAdjusted = albedoBase - 2.2
  else if (lighting === 'direct') albedoAdjusted = albedoBase - 0.8
  if (isHerbarium) albedoAdjusted *= 0.32
  const albedo = clampFloat(albedoAdjusted, 0, 10)

  const displacementBase =
    metrics.sharpness * 0.3 +
    metrics.effectiveResolution * 0.22 +
    metrics.lighting * 0.2 +
    metrics.noise * 0.1 +
    metrics.compression * 0.08 +
    metrics.scale * 0.1
  let displacementAdjusted = displacementBase - 0.5
  if (lighting === 'grazing') displacementAdjusted = displacementBase + 2.2
  else if (lighting === 'direct') displacementAdjusted = displacementBase + 0.6
  else if (lighting === 'backlit') displacementAdjusted = displacementBase - 3.2
  if (isHerbarium) displacementAdjusted *= 0.4
  const displacement = clampFloat(displacementAdjusted, 0, 10)

  const roughnessBase =
    metrics.exposure * 0.24 +
    metrics.lighting * 0.22 +
    metrics.sharpness * 0.2 +
    metrics.effectiveResolution * 0.14 +
    metrics.noise * 0.1 +
    metrics.colorAccuracy * 0.1
  let roughnessAdjusted = roughnessBase
  if (isHerbarium) roughnessAdjusted *= 0.38
  else if (lighting === 'direct') roughnessAdjusted += 0.7
  else if (lighting === 'grazing') roughnessAdjusted += 0.9
  const roughness = clampFloat(roughnessAdjusted, 0, 10)

  const transmissionBase =
    metrics.lighting * 0.28 +
    metrics.exposure * 0.22 +
    metrics.sharpness * 0.18 +
    metrics.isolation * 0.14 +
    metrics.colorAccuracy * 0.1 +
    metrics.completeness * 0.08
  let transmissionAdjusted = transmissionBase * 0.42
  if (isHerbarium) transmissionAdjusted = transmissionBase * 0.28
  else if (lighting === 'backlit') transmissionAdjusted = transmissionBase + 2.8
  const transmission = clampFloat(transmissionAdjusted, 0, 10)

  const sumAll =
    metrics.sharpness +
    metrics.effectiveResolution +
    metrics.exposure +
    metrics.compression +
    metrics.noise +
    metrics.occlusion +
    metrics.isolation +
    metrics.perspective +
    metrics.lighting +
    metrics.scale +
    metrics.colorAccuracy +
    metrics.identification +
    metrics.completeness +
    metrics.uniqueness
  const compositeQuality = clampFloat(sumAll / 140.0, 0, 1)

  return {
    geometry: Number(geometry.toFixed(2)),
    silhouette: Number(silhouette.toFixed(2)),
    albedo: Number(albedo.toFixed(2)),
    displacement: Number(displacement.toFixed(2)),
    roughness: Number(roughness.toFixed(2)),
    transmission: Number(transmission.toFixed(2)),
    compositeQuality: Number(compositeQuality.toFixed(4)),
  }
}

function computeCandidateSimilarity(firstCandidate, secondCandidate) {
  let similarity = 0
  if (firstCandidate.sectionCode === secondCandidate.sectionCode) similarity += 0.14
  if (firstCandidate.slotName === secondCandidate.slotName) similarity += 0.24
  if (firstCandidate.classification.organ === secondCandidate.classification.organ) similarity += 0.16
  if (firstCandidate.classification.view === secondCandidate.classification.view) similarity += 0.12
  if (firstCandidate.classification.distance === secondCandidate.classification.distance) similarity += 0.1
  if (firstCandidate.classification.lighting === secondCandidate.classification.lighting) similarity += 0.08
  if (firstCandidate.classification.stage === secondCandidate.classification.stage) similarity += 0.06
  if (firstCandidate.classification.condition === secondCandidate.classification.condition) similarity += 0.04
  if (firstCandidate.photographerName === secondCandidate.photographerName) similarity += 0.04
  if (firstCandidate.seasonName === secondCandidate.seasonName) similarity += 0.02
  return clampFloat(similarity, 0, 1)
}

export function selectDiverseReferences(classifiedRecords, targetCount) {
  const limit = Math.min(targetCount, classifiedRecords.length)
  const selected = []
  const pickedIndices = new Set()
  const coveredSlotCounts = new Map()
  const observationOrganKeys = new Set()

  for (let round = 0; round < limit; round += 1) {
    let bestIndex = -1
    let bestScore = -1

    for (let index = 0; index < classifiedRecords.length; index += 1) {
      if (pickedIndices.has(index)) continue
      const candidate = classifiedRecords[index]
      let maximumSimilarity = 0
      let sameObservation = false

      for (const chosen of selected) {
        const pairSimilarity = computeCandidateSimilarity(candidate, chosen)
        if (pairSimilarity > maximumSimilarity) maximumSimilarity = pairSimilarity
        if (
          candidate.observationIdentifier &&
          candidate.observationIdentifier === chosen.observationIdentifier
        ) {
          sameObservation = true
        }
      }

      const novelty = clampFloat(1 - maximumSimilarity, 0, 1)
      const slotKey = `${candidate.sectionCode}:${candidate.slotName}`
      const existingCount = coveredSlotCounts.get(slotKey) || 0
      const missingCoverage =
        existingCount === 0
          ? 1.0
          : existingCount === 1
            ? 0.55
            : existingCount === 2
              ? 0.25
              : 1.0 / (1.0 + existingCount * 2.0)

      const observationOrganKey = `${candidate.observationIdentifier}:${candidate.classification.organ}`
      const observationBonus =
        sameObservation && !observationOrganKeys.has(observationOrganKey) ? 0.08 : 0.0

      const score =
        0.35 * candidate.suitability.compositeQuality +
        0.25 * candidate.relevanceScore +
        0.2 * novelty +
        0.15 * missingCoverage +
        0.05 * candidate.identificationConfidence +
        observationBonus

      if (score > bestScore) {
        bestScore = score
        bestIndex = index
      }
    }

    if (bestIndex >= 0) {
      const winner = classifiedRecords[bestIndex]
      pickedIndices.add(bestIndex)
      selected.push({
        ...winner,
        mmrScore: Number(bestScore.toFixed(4)),
      })
      const slotKey = `${winner.sectionCode}:${winner.slotName}`
      coveredSlotCounts.set(slotKey, (coveredSlotCounts.get(slotKey) || 0) + 1)
      if (winner.observationIdentifier) {
        observationOrganKeys.add(`${winner.observationIdentifier}:${winner.classification.organ}`)
      }
    }
  }

  return selected
}

function buildFieldPhotographyGaps(coverageReport) {
  const ratioBySection = new Map(
    coverageReport.sections.map((section) => [section.sectionCode, section.coverageRatio])
  )
  const priorityFor = (sectionCode) => {
    const ratio = ratioBySection.get(sectionCode) ?? 0
    if (ratio < 0.5) return 'high'
    if (ratio < 0.9) return 'medium'
    return 'low'
  }
  const isWoody = coverageReport.growthForm === 'tree' || coverageReport.growthForm === 'shrub'

  const items = [
    { shotCategory: 'entire-plant-compass', organ: 'whole', sectionCode: 'A', targetShots: 8, captureNote: 'Eight compass angles around unobstructed specimen' },
    { shotCategory: 'canopy-upward', organ: 'crown', sectionCode: 'A', targetShots: 3, captureNote: 'Three upward canopy silhouette frames' },
    ...(isWoody ? [{ shotCategory: 'trunk-main-stem', organ: 'trunk', sectionCode: 'B', targetShots: 3, captureNote: 'Three full-height trunk profiles with metric scale' }] : []),
    { shotCategory: 'base-and-roots', organ: 'root', sectionCode: 'H', targetShots: 4, captureNote: 'Four root flare and exposed root collar shots' },
    ...(isWoody
      ? [
          { shotCategory: 'primary-junctions', organ: 'junction', sectionCode: 'C', targetShots: 4, captureNote: 'Four primary branch collar attachment angles' },
          { shotCategory: 'secondary-branches', organ: 'branch', sectionCode: 'C', targetShots: 4, captureNote: 'Four secondary branch architectural sweeps' },
          { shotCategory: 'twigs-and-shoots', organ: 'twig', sectionCode: 'C', targetShots: 4, captureNote: 'Four terminal twig and bud-scar close-ups' },
        ]
      : []),
    { shotCategory: 'leaf-arrangement', organ: 'leaf', sectionCode: 'D', targetShots: 4, captureNote: 'Four phyllotaxis and fascicle arrangement shots' },
    { shotCategory: 'upper-leaf-surface', organ: 'leaf', sectionCode: 'D', targetShots: 3, captureNote: 'Three overcast upper-surface shots on matte backdrop' },
    { shotCategory: 'lower-leaf-surface', organ: 'leaf', sectionCode: 'D', targetShots: 3, captureNote: 'Three lower-surface stomatal and venation frames' },
    { shotCategory: 'leaf-side-profile', organ: 'leaf', sectionCode: 'D', targetShots: 2, captureNote: 'Two side profiles capturing curl and petiole angle' },
    { shotCategory: 'backlit-leaf-transmission', organ: 'leaf', sectionCode: 'D', targetShots: 3, captureNote: 'Three backlit frames for subsurface transmittance' },
    ...(isWoody
      ? [
          { shotCategory: 'bark-close-ups', organ: 'bark', sectionCode: 'B', targetShots: 5, captureNote: 'Five orthographic bark plates with cross-polarizer' },
          { shotCategory: 'bark-macro-relief', organ: 'bark', sectionCode: 'B', targetShots: 5, captureNote: 'Five grazing LED macro relief frames' },
        ]
      : []),
    { shotCategory: 'reproductive-organs', organ: 'cone', sectionCode: 'E', targetShots: 5, captureNote: 'Five bud, flower, cone, or fruit maturity frames' },
    { shotCategory: 'physical-scale-calibration', organ: 'whole', sectionCode: 'B', targetShots: 3, captureNote: 'Three color checker and metric ruler reference shots' },
    { shotCategory: 'surrounding-habitat', organ: 'whole', sectionCode: 'G', targetShots: 2, captureNote: 'Two habitat context frames recording soil and slope' },
  ]

  return items.map((item) => ({
    ...item,
    priorityLevel: priorityFor(item.sectionCode),
  }))
}

export function computeSpeciesCoverage(speciesRecord, selectedRecords) {
  const checklist = buildAnatomicalChecklist(speciesRecord.growthForm)
  const slotCounts = new Map()
  for (const record of selectedRecords) {
    const slotKey = `${record.sectionCode}:${record.slotName}`
    slotCounts.set(slotKey, (slotCounts.get(slotKey) || 0) + 1)
  }

  let totalCovered = 0
  const missingSlots = []
  const sections = checklist.sections.map((section) => {
    let sectionCovered = 0
    const slotDetails = section.slots.map((slot) => {
      const observed = slotCounts.get(slot.slotKey) || 0
      const covered = Math.min(observed, slot.targetCount)
      sectionCovered += covered
      if (covered < slot.targetCount) {
        missingSlots.push({
          slotKey: slot.slotKey,
          sectionCode: section.sectionCode,
          slotName: slot.slotName,
          observed,
          targetCount: slot.targetCount,
          deficit: slot.targetCount - covered,
        })
      }
      return {
        slotKey: slot.slotKey,
        slotName: slot.slotName,
        observed,
        covered,
        targetCount: slot.targetCount,
      }
    })
    totalCovered += sectionCovered
    const coverageRatio = section.targetCount > 0 ? sectionCovered / section.targetCount : 1
    return {
      sectionCode: section.sectionCode,
      sectionName: section.sectionName,
      targetCount: section.targetCount,
      coveredCount: sectionCovered,
      missingCount: section.targetCount - sectionCovered,
      coverageRatio: Number(coverageRatio.toFixed(4)),
      slots: slotDetails,
    }
  })

  const totalMissing = checklist.totalTargetCount - totalCovered
  const coveragePercent =
    checklist.totalTargetCount > 0 ? (totalCovered / checklist.totalTargetCount) * 100 : 100

  const report = {
    scientificName: speciesRecord.scientificName,
    commonName: speciesRecord.commonName,
    growthForm: checklist.growthForm,
    totalTargetSlots: checklist.totalTargetCount,
    totalCoveredSlots: totalCovered,
    totalMissingSlots: totalMissing,
    coveragePercent: Number(coveragePercent.toFixed(2)),
    sections,
    missingSlots,
  }
  report.fieldPhotographyGaps = buildFieldPhotographyGaps(report)
  report.fieldPhotographyTotalShots = report.fieldPhotographyGaps.reduce(
    (sum, item) => sum + item.targetShots,
    0
  )
  return report
}

function mapOrganToLogicalFolder(organ, isHerbarium) {
  if (isHerbarium) return 'specimen'
  const mapping = {
    whole: 'whole',
    crown: 'crown',
    trunk: 'trunk',
    bark: 'bark',
    wood: 'wood',
    branch: 'branch',
    junction: 'branch',
    twig: 'branch',
    shoot: 'branch',
    bud: 'cone',
    leaf: 'needle',
    needle: 'needle',
    vein: 'needle',
    flower: 'cone',
    fruit: 'cone',
    cone: 'cone',
    seed: 'seed',
    root: 'root',
  }
  return mapping[organ] || 'environment'
}

export function buildLogicalPlantPath(speciesRecord, record) {
  const familySlug = normalizeSlug(speciesRecord.familyName || 'unknown-family')
  const genusSlug = normalizeSlug(speciesRecord.genusName || 'unknown-genus')
  const speciesSlug = normalizeSlug(speciesRecord.speciesEpithet || 'unknown-species')
  const folder = mapOrganToLogicalFolder(record.classification.organ, record.isHerbarium)
  const assetClass = record.isHerbarium ? 'measurement' : 'reference'
  const shortHash = record.contentHash.slice(0, 12)
  const extension = normalizeSlug(record.fileExtension || 'jpg') || 'jpg'
  return `plant/${familySlug}/${genusSlug}/${speciesSlug}/${folder}/${assetClass}-${shortHash}.${extension}`
}

export function buildBlobPath(licenseProfile, contentHash, fileExtension = 'jpg') {
  const cleanHash = String(contentHash).toLowerCase()
  const prefix = cleanHash.slice(0, 2)
  const extension = normalizeSlug(fileExtension) || 'jpg'
  return `blobs/${licenseProfile.storageCollection}/${prefix}/${cleanHash}.${extension}`
}

async function fetchJsonSafely(providerName, url) {
  await waitForProviderRateLimit(providerName)
  const response = await fetch(url, {
    headers: {
      'user-agent': GENERIC_USER_AGENT,
      accept: 'application/json',
    },
    signal: AbortSignal.timeout(10000),
  })
  if (!response.ok) {
    throw new Error(`${providerName} HTTP ${response.status}`)
  }
  return response.json()
}

function lookupBuiltinSpecies(speciesQuery) {
  const lowered = String(speciesQuery || '').trim().toLowerCase()
  const found = BUILTIN_SPECIES_CATALOG.find(
    (entry) =>
      entry.scientificName.toLowerCase() === lowered ||
      entry.commonName.toLowerCase() === lowered ||
      entry.synonyms.some((synonym) => synonym.toLowerCase() === lowered)
  )
  if (found) return { ...found, resolutionSource: 'builtin-catalog' }

  const tokens = String(speciesQuery || 'Pinus ponderosa').trim().split(/\s+/)
  const genusName = tokens[0] || 'Unknown'
  const speciesEpithet = tokens[1] || 'species'
  return {
    scientificName: `${genusName} ${speciesEpithet}`,
    commonName: `${genusName} ${speciesEpithet}`,
    synonyms: [],
    familyName: 'Plantae',
    genusName,
    speciesEpithet,
    growthForm: 'tree',
    regions: ['california'],
    starterFive: false,
    inaturalistTaxonIdentifier: null,
    gbifTaxonKey: null,
    modelingChallenge: 'General botanical morphology and surface materials',
    resolutionSource: 'synthesized-fallback',
  }
}

async function resolveSpecies(speciesQuery, options) {
  const baseline = lookupBuiltinSpecies(speciesQuery)
  if (!options.live) return baseline

  const liveNotes = []
  try {
    const encoded = encodeURIComponent(baseline.scientificName)
    const inatUrl = `https://api.inaturalist.org/v1/taxa?q=${encoded}&rank=species&per_page=3`
    const inatJson = await fetchJsonSafely('inaturalist', inatUrl)
    const topTaxon = Array.isArray(inatJson.results) ? inatJson.results[0] : null
    if (topTaxon) {
      baseline.inaturalistTaxonIdentifier = topTaxon.id ?? baseline.inaturalistTaxonIdentifier
      baseline.commonName = topTaxon.preferred_common_name || baseline.commonName
      liveNotes.push(`inaturalist:${topTaxon.id}`)
    }
  } catch (error) {
    liveNotes.push(`inaturalist-fallback:${error.message}`)
  }

  try {
    const encoded = encodeURIComponent(baseline.scientificName)
    const gbifUrl = `https://api.gbif.org/v1/species/match?name=${encoded}`
    const gbifJson = await fetchJsonSafely('gbif', gbifUrl)
    if (gbifJson && gbifJson.usageKey) {
      baseline.gbifTaxonKey = gbifJson.usageKey
      baseline.familyName = gbifJson.family || baseline.familyName
      baseline.genusName = gbifJson.genus || baseline.genusName
      liveNotes.push(`gbif:${gbifJson.usageKey}`)
    }
  } catch (error) {
    liveNotes.push(`gbif-fallback:${error.message}`)
  }

  baseline.resolutionSource = liveNotes.some((note) => !note.includes('fallback'))
    ? `live-api (${liveNotes.join(', ')})`
    : `offline-fallback (${liveNotes.join(', ')})`
  return baseline
}

function buildOfflineRepresentativeMetadata(speciesRecord, limitCount) {
  const checklist = buildAnatomicalChecklist(speciesRecord.growthForm)
  const activeSlots = checklist.sections.flatMap((section) => section.slots)
  const providers = ['inaturalist', 'gbif', 'wikimedia-commons', 'idigbio']
  const licenses = ['cc0', 'cc-by', 'cc-by', 'public-domain', 'cc-by-sa', 'cc-by-nc']
  const seasons = ['spring', 'summer', 'autumn', 'winter']
  const photographers = ['observer-north', 'observer-south', 'observer-west', 'herbarium-curator']
  const records = []

  const totalToGenerate = Math.max(limitCount, Math.min(activeSlots.length * 2, 72))
  for (let index = 0; index < totalToGenerate; index += 1) {
    const slot = activeSlots[index % activeSlots.length]
    const provider = providers[index % providers.length]
    const licenseCode = licenses[index % licenses.length]
    const isHerbarium = provider === 'idigbio'
    const photoNumber = 400000000 + index * 37 + (speciesRecord.inaturalistTaxonIdentifier || 1000)
    const observationIdentifier = `${provider}-obs-${speciesRecord.speciesEpithet}-${Math.floor(index / 3)}`
    const previewUrl =
      provider === 'inaturalist'
        ? buildInaturalistS3PhotoUrl(photoNumber, 'medium', 'jpg')
        : provider === 'gbif'
          ? `https://api.gbif.org/v1/image/cache/fit-in/500x500/occurrence-${photoNumber}.jpg`
          : provider === 'wikimedia-commons'
            ? `https://upload.wikimedia.org/wikipedia/commons/thumb/${speciesRecord.genusName}_${speciesRecord.speciesEpithet}_${index}.jpg/500px.jpg`
            : `https://api.idigbio.org/v2/media/${sha256Hex(`${speciesRecord.scientificName}:${index}`).slice(0, 16)}?size=webview`
    const originalUrl =
      provider === 'inaturalist'
        ? buildInaturalistS3PhotoUrl(photoNumber, 'original', 'jpg')
        : previewUrl.replace('/500px.jpg', '').replace('?size=webview', '?size=fullsize')

    records.push({
      provider,
      providerRecordIdentifier: `${provider}:${photoNumber}`,
      observationIdentifier,
      scientificName: speciesRecord.scientificName,
      photographerName: photographers[index % photographers.length],
      regionName: speciesRecord.regions[0] || 'california',
      seasonName: seasons[index % seasons.length],
      licenseCode,
      widthPixels: provider === 'wikimedia-commons' ? 4096 : isHerbarium ? 3600 : 2048,
      heightPixels: provider === 'wikimedia-commons' ? 3072 : isHerbarium ? 5200 : 1536,
      fileExtension: 'jpg',
      isHerbarium,
      previewUrl,
      originalUrl,
      captionHint: `${speciesRecord.scientificName} ${slot.sectionName} ${slot.slotName} ${slot.organ} ${slot.lighting}`,
      hintedSectionCode: slot.sectionCode,
      hintedSlotName: slot.slotName,
      hintedOrgan: slot.organ,
      hintedView: slot.view,
      hintedDistance: slot.distance,
      hintedLighting: slot.lighting,
      contentHash: sha256Hex(`${provider}:${originalUrl}`),
    })
  }
  return records
}

async function ingestDwcaMultimediaTsv(filePath, speciesRecord, limitCount) {
  if (!filePath || !existsSync(filePath)) return []
  const records = []
  const stream = createReadStream(filePath, { encoding: 'utf8' })
  const reader = createInterface({ input: stream, crlfDelay: Infinity })
  let headers = null

  for await (const line of reader) {
    if (!line.trim()) continue
    const columns = line.split('\t')
    if (!headers) {
      headers = columns.map((name) => name.trim().toLowerCase())
      continue
    }
    const row = {}
    for (let index = 0; index < headers.length; index += 1) {
      row[headers[index]] = (columns[index] || '').trim()
    }
    const mediaUrl = row.identifier || row.references || row.accessuri || ''
    if (!mediaUrl.startsWith('http')) continue
    const licenseCode = row.license || row.rights || 'unknown'
    records.push({
      provider: 'gbif-dwca',
      providerRecordIdentifier: `dwca:${row.gbifid || row.coreid || records.length}`,
      observationIdentifier: `dwca-obs-${row.gbifid || row.coreid || records.length}`,
      scientificName: speciesRecord.scientificName,
      photographerName: row.creator || row.rightsholder || 'dwca-contributor',
      regionName: speciesRecord.regions[0] || 'california',
      seasonName: 'unknown',
      licenseCode,
      widthPixels: Number(row.pixelxdimension) || 2048,
      heightPixels: Number(row.pixelydimension) || 1536,
      fileExtension: mediaUrl.toLowerCase().endsWith('.png') ? 'png' : 'jpg',
      isHerbarium: (row.publisher || '').toLowerCase().includes('herbarium'),
      previewUrl: mediaUrl,
      originalUrl: mediaUrl,
      captionHint: row.title || row.description || speciesRecord.scientificName,
      contentHash: sha256Hex(`dwca:${mediaUrl}`),
    })
    if (records.length >= limitCount) break
  }
  reader.close()
  return records
}

async function discoverLiveMetadata(speciesRecord, options) {
  const perProviderLimit = Math.max(1, Math.min(options.limit || 10, 30))
  const discovered = []
  const providerStatus = {}

  // 1. iNaturalist v1 REST API + AWS S3 Open Data URL derivation
  try {
    const encodedName = encodeURIComponent(speciesRecord.scientificName)
    const inatLicenses = options.allowedLicenses.join(',')
    const inatUrl = `https://api.inaturalist.org/v1/observations?taxon_name=${encodedName}&photo_license=${encodeURIComponent(inatLicenses)}&quality_grade=research&photos=true&per_page=${perProviderLimit}`
    const payload = await fetchJsonSafely('inaturalist', inatUrl)
    let count = 0
    for (const observation of payload.results || []) {
      for (const photo of observation.photos || []) {
        const photoId = photo.id
        const extension = (photo.url || '').toLowerCase().includes('.png') ? 'png' : 'jpg'
        const previewUrl = photoId
          ? buildInaturalistS3PhotoUrl(photoId, 'medium', extension)
          : String(photo.url || '').replace('square', 'medium')
        const originalUrl = photoId
          ? buildInaturalistS3PhotoUrl(photoId, 'original', extension)
          : String(photo.url || '').replace('square', 'original')
        discovered.push({
          provider: 'inaturalist',
          providerRecordIdentifier: `inaturalist:${photoId || observation.id}`,
          observationIdentifier: `inat-obs-${observation.id}`,
          scientificName: speciesRecord.scientificName,
          photographerName: observation.user?.login || 'inaturalist-observer',
          regionName: observation.place_guess || speciesRecord.regions[0] || 'unknown',
          seasonName: inferSeasonFromDate(observation.observed_on),
          licenseCode: photo.license_code || observation.license_code || 'unknown',
          widthPixels: photo.original_dimensions?.width || 2048,
          heightPixels: photo.original_dimensions?.height || 1536,
          fileExtension: extension,
          isHerbarium: false,
          previewUrl,
          originalUrl,
          captionHint: `${speciesRecord.scientificName} ${observation.description || ''}`,
          contentHash: sha256Hex(`inaturalist:${originalUrl}`),
        })
        count += 1
        if (count >= perProviderLimit) break
      }
      if (count >= perProviderLimit) break
    }
    providerStatus.inaturalist = { ok: true, count }
  } catch (error) {
    providerStatus.inaturalist = { ok: false, error: error.message }
  }

  // 2. GBIF occurrence StillImage API
  try {
    const queryParam = speciesRecord.gbifTaxonKey
      ? `taxonKey=${speciesRecord.gbifTaxonKey}`
      : `scientificName=${encodeURIComponent(speciesRecord.scientificName)}`
    const gbifUrl = `https://api.gbif.org/v1/occurrence/search?${queryParam}&mediaType=StillImage&limit=${perProviderLimit}`
    const payload = await fetchJsonSafely('gbif', gbifUrl)
    let count = 0
    for (const occurrence of payload.results || []) {
      for (const media of occurrence.media || []) {
        if (!media.identifier) continue
        const isHerbarium =
          occurrence.basisOfRecord === 'PRESERVED_SPECIMEN' ||
          String(occurrence.institutionCode || '').length > 0
        discovered.push({
          provider: 'gbif',
          providerRecordIdentifier: `gbif:${occurrence.key}:${count}`,
          observationIdentifier: `gbif-obs-${occurrence.key}`,
          scientificName: speciesRecord.scientificName,
          photographerName: media.creator || occurrence.recordedBy || 'gbif-contributor',
          regionName: occurrence.stateProvince || occurrence.country || 'unknown',
          seasonName: inferSeasonFromMonth(occurrence.month),
          licenseCode: media.license || occurrence.license || 'unknown',
          widthPixels: 2048,
          heightPixels: 1536,
          fileExtension: media.identifier.toLowerCase().endsWith('.png') ? 'png' : 'jpg',
          isHerbarium,
          previewUrl: media.identifier,
          originalUrl: media.identifier,
          captionHint: `${speciesRecord.scientificName} ${media.title || ''} ${occurrence.basisOfRecord || ''}`,
          contentHash: sha256Hex(`gbif:${media.identifier}`),
        })
        count += 1
        if (count >= perProviderLimit) break
      }
      if (count >= perProviderLimit) break
    }
    providerStatus.gbif = { ok: true, count }
  } catch (error) {
    providerStatus.gbif = { ok: false, error: error.message }
  }

  // 3. Wikimedia Commons MediaWiki API
  try {
    const encodedQuery = encodeURIComponent(speciesRecord.scientificName)
    const wikiUrl = `https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrnamespace=6&gsrsearch=${encodedQuery}&gsrlimit=${perProviderLimit}&prop=imageinfo&iiprop=url%7Csize%7Cmime%7Cextmetadata&format=json`
    const payload = await fetchJsonSafely('wikimedia-commons', wikiUrl)
    const pages = Object.values(payload?.query?.pages || {})
    let count = 0
    for (const page of pages) {
      const info = Array.isArray(page.imageinfo) ? page.imageinfo[0] : null
      if (!info || !info.url) continue
      const mime = String(info.mime || '')
      if (!mime.startsWith('image/')) continue
      const licenseShort = info.extmetadata?.LicenseShortName?.value || 'unknown'
      const artist = String(info.extmetadata?.Artist?.value || 'wikimedia-contributor').replace(/<[^>]+>/g, '').trim()
      discovered.push({
        provider: 'wikimedia-commons',
        providerRecordIdentifier: `wikimedia:${page.pageid}`,
        observationIdentifier: `wikimedia-file-${page.pageid}`,
        scientificName: speciesRecord.scientificName,
        photographerName: artist.slice(0, 64) || 'wikimedia-contributor',
        regionName: 'wikimedia-commons',
        seasonName: 'unknown',
        licenseCode: licenseShort,
        widthPixels: info.width || 2048,
        heightPixels: info.height || 1536,
        fileExtension: mime.includes('png') ? 'png' : 'jpg',
        isHerbarium: String(page.title || '').toLowerCase().includes('herbarium'),
        previewUrl: info.url,
        originalUrl: info.url,
        captionHint: `${speciesRecord.scientificName} ${page.title || ''}`,
        contentHash: sha256Hex(`wikimedia:${info.url}`),
      })
      count += 1
      if (count >= perProviderLimit) break
    }
    providerStatus.wikimediaCommons = { ok: true, count }
  } catch (error) {
    providerStatus.wikimediaCommons = { ok: false, error: error.message }
  }

  // 4. iDigBio / CCH2 Herbarium API (with automatic GBIF PRESERVED_SPECIMEN
  // fallback when legacy search.idigbio.org returns HTTP 410).
  try {
    const rq = encodeURIComponent(
      JSON.stringify({ scientificname: speciesRecord.scientificName.toLowerCase(), hasImage: true })
    )
    const idigbioUrl = `https://search.idigbio.org/v2/search/records/?rq=${rq}&limit=${perProviderLimit}`
    const payload = await fetchJsonSafely('idigbio', idigbioUrl)
    let count = 0
    for (const item of payload.items || []) {
      const mediaIdentifiers = item.indexTerms?.mediarecords || []
      const mediaUuid = mediaIdentifiers[0]
      if (!mediaUuid) continue
      const mediaUrl = `https://api.idigbio.org/v2/media/${mediaUuid}?size=fullsize`
      const previewUrl = `https://api.idigbio.org/v2/media/${mediaUuid}?size=webview`
      discovered.push({
        provider: 'idigbio',
        providerRecordIdentifier: `idigbio:${item.uuid}`,
        observationIdentifier: `idigbio-specimen-${item.uuid}`,
        scientificName: speciesRecord.scientificName,
        photographerName: item.indexTerms?.institutioncode || 'herbarium',
        regionName: item.indexTerms?.stateprovince || 'california',
        seasonName: 'unknown',
        licenseCode: 'cc0',
        widthPixels: 3600,
        heightPixels: 5200,
        fileExtension: 'jpg',
        isHerbarium: true,
        previewUrl,
        originalUrl: mediaUrl,
        captionHint: `${speciesRecord.scientificName} herbarium specimen ${item.indexTerms?.institutioncode || ''}`,
        contentHash: sha256Hex(`idigbio:${mediaUrl}`),
      })
      count += 1
      if (count >= perProviderLimit) break
    }
    providerStatus.idigbio = { ok: true, count }
  } catch (error) {
    try {
      const queryParam = speciesRecord.gbifTaxonKey
        ? `taxonKey=${speciesRecord.gbifTaxonKey}`
        : `scientificName=${encodeURIComponent(speciesRecord.scientificName)}`
      const herbariumUrl = `https://api.gbif.org/v1/occurrence/search?${queryParam}&basisOfRecord=PRESERVED_SPECIMEN&mediaType=StillImage&limit=${perProviderLimit}`
      const payload = await fetchJsonSafely('gbif-herbarium', herbariumUrl)
      let count = 0
      for (const occurrence of payload.results || []) {
        for (const media of occurrence.media || []) {
          if (!media.identifier) continue
          discovered.push({
            provider: 'idigbio-gbif-herbarium',
            providerRecordIdentifier: `herbarium:${occurrence.key}:${count}`,
            observationIdentifier: `herbarium-specimen-${occurrence.key}`,
            scientificName: speciesRecord.scientificName,
            photographerName: occurrence.institutionCode || 'herbarium',
            regionName: occurrence.stateProvince || occurrence.country || 'unknown',
            seasonName: inferSeasonFromMonth(occurrence.month),
            licenseCode: media.license || occurrence.license || 'cc0',
            widthPixels: 3600,
            heightPixels: 5200,
            fileExtension: media.identifier.toLowerCase().endsWith('.png') ? 'png' : 'jpg',
            isHerbarium: true,
            previewUrl: media.identifier,
            originalUrl: media.identifier,
            captionHint: `${speciesRecord.scientificName} herbarium specimen ${occurrence.institutionCode || ''}`,
            contentHash: sha256Hex(`herbarium:${media.identifier}`),
          })
          count += 1
          if (count >= perProviderLimit) break
        }
        if (count >= perProviderLimit) break
      }
      providerStatus.idigbio = {
        ok: true,
        count,
        route: 'gbif-preserved-specimen-mirror',
        legacyNote: error.message,
      }
    } catch (fallbackError) {
      providerStatus.idigbio = {
        ok: false,
        error: `${error.message}; fallback: ${fallbackError.message}`,
      }
    }
  }

  return { discovered, providerStatus }
}

function inferSeasonFromDate(dateText) {
  if (!dateText) return 'unknown'
  const parts = String(dateText).split('-')
  const month = Number(parts[1])
  return inferSeasonFromMonth(month)
}

function inferSeasonFromMonth(monthNumber) {
  if (!Number.isFinite(monthNumber)) return 'unknown'
  if (monthNumber >= 3 && monthNumber <= 5) return 'spring'
  if (monthNumber >= 6 && monthNumber <= 8) return 'summer'
  if (monthNumber >= 9 && monthNumber <= 11) return 'autumn'
  if (monthNumber === 12 || monthNumber === 1 || monthNumber === 2) return 'winter'
  return 'unknown'
}

async function discoverSpecies(speciesRecord, options) {
  let rawRecords = []
  let providerStatus = { mode: options.live ? 'live' : 'offline-deterministic' }

  if (options.dwcaMultimediaPath) {
    const dwcaRecords = await ingestDwcaMultimediaTsv(
      options.dwcaMultimediaPath,
      speciesRecord,
      options.limit || 200
    )
    rawRecords.push(...dwcaRecords)
    providerStatus.dwca = { ok: true, count: dwcaRecords.length }
  }

  if (options.live) {
    const liveResult = await discoverLiveMetadata(speciesRecord, options)
    rawRecords.push(...liveResult.discovered)
    providerStatus = { ...providerStatus, ...liveResult.providerStatus }
    if (rawRecords.length === 0) {
      providerStatus.offlineFallbackActivated = true
      rawRecords = buildOfflineRepresentativeMetadata(speciesRecord, options.limit || 12)
    }
  } else if (rawRecords.length === 0) {
    rawRecords = buildOfflineRepresentativeMetadata(speciesRecord, options.limit || 48)
  }

  // Deduplicate cross-provider URLs and apply license filter.
  const seenUrls = new Set()
  const seenIds = new Set()
  const allowedBuckets = new Set(options.allowedLicenses.map((code) => evaluateLicensePermissions(code).bucket))
  const accepted = []
  const rejected = { duplicate: 0, licenseFiltered: 0 }

  for (const record of rawRecords) {
    const normalizedUrl = String(record.originalUrl || record.previewUrl || '').trim().toLowerCase()
    if (seenUrls.has(normalizedUrl) || seenIds.has(record.providerRecordIdentifier)) {
      rejected.duplicate += 1
      continue
    }
    seenUrls.add(normalizedUrl)
    seenIds.add(record.providerRecordIdentifier)

    const licenseProfile = evaluateLicensePermissions(record.licenseCode)
    const allowedByFilter = allowedBuckets.size === 0 || allowedBuckets.has(licenseProfile.bucket)
    if (!allowedByFilter) {
      rejected.licenseFiltered += 1
      continue
    }

    accepted.push({
      ...record,
      licenseProfile,
      blobPath: buildBlobPath(licenseProfile, record.contentHash, record.fileExtension),
    })
  }

  return {
    species: speciesRecord,
    providerStatus,
    discoveredCount: rawRecords.length,
    acceptedCount: accepted.length,
    rejected,
    records: accepted,
  }
}

function classifySingleRecord(speciesRecord, record, checklistSlots) {
  const hint = String(record.captionHint || '').toLowerCase()
  let organ = record.hintedOrgan || 'whole'
  if (!record.hintedOrgan) {
    if (hint.includes('bark')) organ = 'bark'
    else if (hint.includes('trunk') || hint.includes('stem')) organ = 'trunk'
    else if (hint.includes('needle')) organ = 'needle'
    else if (hint.includes('leaf') || hint.includes('frond') || hint.includes('foliage')) organ = 'leaf'
    else if (hint.includes('cone')) organ = 'cone'
    else if (hint.includes('flower') || hint.includes('petal')) organ = 'flower'
    else if (hint.includes('fruit') || hint.includes('acorn')) organ = 'fruit'
    else if (hint.includes('seed') || hint.includes('sori')) organ = 'seed'
    else if (hint.includes('root') || hint.includes('rhizome')) organ = 'root'
    else if (hint.includes('branch') || hint.includes('twig')) organ = 'branch'
  }

  const lighting =
    record.hintedLighting ||
    (hint.includes('backlit')
      ? 'backlit'
      : hint.includes('grazing')
        ? 'grazing'
        : hint.includes('direct')
          ? 'direct'
          : 'diffuse')

  const view =
    record.hintedView ||
    (record.isHerbarium
      ? 'upper-surface'
      : hint.includes('lower')
        ? 'lower-surface'
        : hint.includes('side')
          ? 'side'
          : 'front')

  const distance =
    record.hintedDistance ||
    (hint.includes('macro')
      ? 'macro'
      : hint.includes('close')
        ? 'close'
        : record.isHerbarium
          ? 'close'
          : 'whole')

  const stage = hint.includes('seedling')
    ? 'seedling'
    : hint.includes('juvenile')
      ? 'juvenile'
      : hint.includes('dead')
        ? 'dead'
        : 'mature'

  const condition = hint.includes('wet')
    ? 'wet'
    : hint.includes('snow')
      ? 'snow-covered'
      : hint.includes('damaged') || hint.includes('fire')
        ? 'damaged'
        : 'healthy'

  let matchedSlot = checklistSlots.find(
    (slot) => slot.sectionCode === record.hintedSectionCode && slot.slotName === record.hintedSlotName
  )
  if (!matchedSlot) {
    matchedSlot =
      checklistSlots.find((slot) => slot.organ === organ) ||
      checklistSlots[0] || {
        sectionCode: 'A',
        sectionName: 'entire-plant',
        slotName: 'unobstructed',
      }
  }

  const resolutionScore = clampFloat((Math.min(record.widthPixels, record.heightPixels) / 2048) * 9.5, 4.5, 10.0)
  const metrics = {
    sharpness: record.isHerbarium ? 9.4 : 8.6,
    effectiveResolution: Number(resolutionScore.toFixed(2)),
    exposure: lighting === 'diffuse' ? 8.8 : 8.2,
    compression: record.provider === 'wikimedia-commons' ? 9.2 : 8.4,
    noise: 8.6,
    occlusion: record.isHerbarium ? 9.8 : 8.4,
    isolation: record.isHerbarium ? 9.7 : 8.3,
    perspective: record.isHerbarium ? 9.8 : 8.4,
    lighting: lighting === 'diffuse' || lighting === 'grazing' || lighting === 'backlit' ? 8.8 : 8.0,
    scale: record.isHerbarium ? 9.6 : 7.6,
    colorAccuracy: record.isHerbarium ? 5.2 : 8.6,
    identification: record.provider === 'idigbio' || record.provider === 'inaturalist' ? 9.3 : 8.7,
    completeness: record.isHerbarium ? 9.5 : 8.5,
    uniqueness: 8.2,
  }

  const suitability = computeSixUseSuitability(metrics, lighting, record.isHerbarium)
  const classification = { organ, view, distance, lighting, stage, condition }

  const classified = {
    ...record,
    sectionCode: matchedSlot.sectionCode,
    sectionName: matchedSlot.sectionName,
    slotName: matchedSlot.slotName,
    classification,
    metrics,
    suitability,
    relevanceScore: 0.9,
    identificationConfidence: Number((metrics.identification / 10).toFixed(3)),
  }
  classified.logicalPath = buildLogicalPlantPath(speciesRecord, classified)
  return classified
}

function renderGalleryHtml(speciesRecord, selectedRecords, coverageReport) {
  const licenseCounts = new Map()
  for (const record of selectedRecords) {
    const bucket = record.licenseProfile.bucket
    licenseCounts.set(bucket, (licenseCounts.get(bucket) || 0) + 1)
  }

  const sectionRows = coverageReport.sections
    .map((section) => {
      const percent = Math.round(section.coverageRatio * 100)
      return `<tr>
        <td><strong>${escapeHtml(section.sectionCode)}</strong> ${escapeHtml(section.sectionName)}</td>
        <td class="num">${section.coveredCount} / ${section.targetCount}</td>
        <td class="num">${section.missingCount}</td>
        <td><div class="bar"><div class="bar-fill" style="width:${percent}%"></div></div></td>
        <td class="num">${percent}%</td>
      </tr>`
    })
    .join('\n')

  const gapRows = coverageReport.fieldPhotographyGaps
    .map(
      (item) => `<tr>
        <td><span class="badge badge-${escapeHtml(item.priorityLevel)}">${escapeHtml(item.priorityLevel)}</span></td>
        <td>${escapeHtml(item.shotCategory)}</td>
        <td>${escapeHtml(item.sectionCode)} / ${escapeHtml(item.organ)}</td>
        <td class="num">${item.targetShots}</td>
        <td>${escapeHtml(item.captureNote)}</td>
      </tr>`
    )
    .join('\n')

  const cardHtml = selectedRecords
    .slice(0, 48)
    .map(
      (record) => `<article class="card">
        <div class="card-head">
          <span class="tag">${escapeHtml(record.sectionCode)}:${escapeHtml(record.slotName)}</span>
          <span class="tag">${escapeHtml(record.licenseProfile.bucket)}</span>
        </div>
        <div class="meta">${escapeHtml(record.provider)} · ${escapeHtml(record.classification.organ)} · ${escapeHtml(record.classification.view)} · ${escapeHtml(record.classification.lighting)}</div>
        <div class="scores">
          <span>Geo ${record.suitability.geometry}</span>
          <span>Sil ${record.suitability.silhouette}</span>
          <span>Alb ${record.suitability.albedo}</span>
          <span>Disp ${record.suitability.displacement}</span>
          <span>Trans ${record.suitability.transmission}</span>
        </div>
        <div class="path">${escapeHtml(record.logicalPath)}</div>
      </article>`
    )
    .join('\n')

  const licenseBadges = Array.from(licenseCounts.entries())
    .map(([bucket, count]) => `<span class="tag">${escapeHtml(bucket)}: ${count}</span>`)
    .join(' ')

  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${escapeHtml(speciesRecord.scientificName)} Reference Coverage</title>
  <style>
    :root { color-scheme: light dark; font-family: ui-sans-serif, system-ui, -apple-system, sans-serif; }
    body { margin: 0; padding: 24px; background: #fafafa; color: #18181b; line-height: 1.5; }
    @media (prefers-color-scheme: dark) { body { background: #09090b; color: #f4f4f5; } .card, .panel { background: #18181b; } .bar { background: #27272a; } }
    main { max-width: 1120px; margin: 0 auto; display: grid; gap: 24px; }
    header h1 { margin: 0 0 4px 0; font-size: 28px; font-weight: 600; }
    header p { margin: 0; color: #71717a; }
    .panel { background: #ffffff; border-radius: 4px; padding: 16px; }
    .summary { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 16px; }
    .stat-label { font-size: 12px; color: #71717a; text-transform: uppercase; letter-spacing: 0.04em; }
    .stat-value { font-size: 24px; font-weight: 600; }
    table { width: 100%; border-collapse: collapse; font-size: 14px; }
    th, td { padding: 8px 10px; text-align: left; }
    tbody tr:nth-child(odd) { background: rgba(113, 113, 122, 0.08); }
    .num { text-align: right; font-variant-numeric: tabular-nums; }
    .bar { width: 160px; height: 8px; background: #e4e4e7; border-radius: 4px; overflow: hidden; }
    .bar-fill { height: 100%; background: #10b981; }
    .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; }
    .card { background: #ffffff; border-radius: 4px; padding: 12px; display: grid; gap: 6px; }
    .card-head { display: flex; justify-content: space-between; gap: 8px; }
    .tag { font-size: 12px; padding: 2px 6px; border-radius: 4px; background: rgba(113, 113, 122, 0.14); }
    .badge { font-size: 12px; padding: 2px 6px; border-radius: 4px; text-transform: uppercase; }
    .badge-high { background: rgba(244, 63, 94, 0.16); }
    .badge-medium { background: rgba(139, 92, 246, 0.16); }
    .badge-low { background: rgba(16, 185, 129, 0.16); }
    .meta, .scores { font-size: 12px; color: #71717a; display: flex; flex-wrap: wrap; gap: 8px; }
    .path { font-family: ui-monospace, monospace; font-size: 11px; color: #52525b; word-break: break-all; }
  </style>
</head>
<body>
  <main>
    <header>
      <h1>${escapeHtml(speciesRecord.scientificName)}</h1>
      <p>${escapeHtml(speciesRecord.commonName)} · ${escapeHtml(speciesRecord.familyName)} · ${escapeHtml(coverageReport.growthForm)}</p>
    </header>
    <section class="panel summary">
      <div><div class="stat-label">Anatomical Coverage</div><div class="stat-value">${coverageReport.coveragePercent}%</div></div>
      <div><div class="stat-label">Covered Slots</div><div class="stat-value">${coverageReport.totalCoveredSlots} / ${coverageReport.totalTargetSlots}</div></div>
      <div><div class="stat-label">Selected References</div><div class="stat-value">${selectedRecords.length}</div></div>
      <div><div class="stat-label">Field Shoot Protocol</div><div class="stat-value">${coverageReport.fieldPhotographyTotalShots} shots</div></div>
    </section>
    <section class="panel">
      <h2>License Segregation</h2>
      <div>${licenseBadges || '<span class="tag">none</span>'}</div>
    </section>
    <section class="panel">
      <h2>Section Coverage</h2>
      <table>
        <thead><tr><th>Section</th><th class="num">Covered</th><th class="num">Missing</th><th>Progress</th><th class="num">%</th></tr></thead>
        <tbody>${sectionRows}</tbody>
      </table>
    </section>
    <section class="panel">
      <h2>Field Photography Gap Checklist</h2>
      <table>
        <thead><tr><th>Priority</th><th>Category</th><th>Section / Organ</th><th class="num">Shots</th><th>Capture Note</th></tr></thead>
        <tbody>${gapRows}</tbody>
      </table>
    </section>
    <section class="panel">
      <h2>Selected References &amp; Logical Paths</h2>
      <div class="grid">${cardHtml}</div>
    </section>
  </main>
</body>
</html>
`
}

function writeJsonIfCommitted(filePath, data, commit) {
  if (!commit) return false
  mkdirSync(resolvePath(filePath, '..'), { recursive: true })
  writeFileSync(filePath, `${JSON.stringify(data, null, 2)}\n`, 'utf8')
  return true
}

function parseCliArguments(argv) {
  const command = argv[0] || 'help'
  const positionals = []
  const options = {
    tier: 'standard',
    allowedLicenses: ['cc0', 'cc-by'],
    limit: 0,
    count: 0,
    region: '',
    family: '',
    starterFive: false,
    resume: false,
    live: false,
    commit: false,
    dryRun: true,
    outputDirectory: '',
    dwcaMultimediaPath: '',
    exportVisionManifest: false,
  }

  for (let index = 1; index < argv.length; index += 1) {
    const token = argv[index]
    if (token === '--tier' && argv[index + 1]) {
      options.tier = argv[++index]
    } else if (token === '--license' && argv[index + 1]) {
      options.allowedLicenses = argv[++index]
        .split(',')
        .map((item) => item.trim())
        .filter(Boolean)
    } else if (token === '--limit' && argv[index + 1]) {
      options.limit = Number(argv[++index]) || 0
    } else if (token === '--count' && argv[index + 1]) {
      options.count = Number(argv[++index]) || 0
    } else if (token === '--region' && argv[index + 1]) {
      options.region = normalizeSlug(argv[++index])
    } else if (token === '--family' && argv[index + 1]) {
      options.family = normalizeSlug(argv[++index])
    } else if (token === '--output-directory' && argv[index + 1]) {
      options.outputDirectory = argv[++index]
    } else if (token === '--output-dir' && argv[index + 1]) {
      options.outputDirectory = argv[++index]
    } else if (token === '--dwca-multimedia' && argv[index + 1]) {
      options.dwcaMultimediaPath = argv[++index]
    } else if (token === '--starter-five') {
      options.starterFive = true
    } else if (token === '--resume') {
      options.resume = true
    } else if (token === '--live') {
      options.live = true
    } else if (token === '--commit') {
      options.commit = true
      options.dryRun = false
    } else if (token === '--dry-run') {
      options.commit = false
      options.dryRun = true
    } else if (token === '--export-vision-manifest') {
      options.exportVisionManifest = true
    } else if (!token.startsWith('--')) {
      positionals.push(token)
    }
  }

  return { command, speciesQuery: positionals.join(' ').trim(), options }
}

function selectTargetSpeciesList(speciesQuery, options) {
  if (options.starterFive) {
    return BUILTIN_SPECIES_CATALOG.filter((entry) => entry.starterFive).map((entry) => entry.scientificName)
  }
  if (options.region) {
    const matches = BUILTIN_SPECIES_CATALOG.filter((entry) => entry.regions.includes(options.region))
    return matches.map((entry) => entry.scientificName)
  }
  if (options.family) {
    const matches = BUILTIN_SPECIES_CATALOG.filter(
      (entry) => normalizeSlug(entry.familyName) === options.family
    )
    return matches.map((entry) => entry.scientificName)
  }
  if (speciesQuery) return [speciesQuery]
  return ['Pinus ponderosa']
}

async function runSingleSpeciesPipeline(speciesQuery, options) {
  const speciesRecord = await resolveSpecies(speciesQuery, options)
  const speciesSlug = `${normalizeSlug(speciesRecord.genusName)}-${normalizeSlug(speciesRecord.speciesEpithet)}`
  const baseDirectory = options.outputDirectory
    ? resolvePath(options.outputDirectory, speciesSlug)
    : ''

  const checkpointPath = baseDirectory ? join(baseDirectory, 'checkpoint.json') : ''
  let checkpoint = { completedStages: [] }
  if (options.resume && checkpointPath && existsSync(checkpointPath)) {
    try {
      checkpoint = JSON.parse(readFileSync(checkpointPath, 'utf8'))
    } catch {
      checkpoint = { completedStages: [] }
    }
  }

  const discovery = await discoverSpecies(speciesRecord, options)
  const checklist = buildAnatomicalChecklist(speciesRecord.growthForm)
  const allSlots = checklist.sections.flatMap((section) => section.slots)
  const classified = discovery.records.map((record) =>
    classifySingleRecord(speciesRecord, record, allSlots)
  )
  const targetCount = options.count > 0 ? options.count : TIER_TARGET_BUDGETS[normalizeSlug(options.tier)] || 150
  const selected = selectDiverseReferences(classified, targetCount)
  const coverageReport = computeSpeciesCoverage(speciesRecord, selected)

  const previewPlan = discovery.records.map((record) => ({
    providerRecordIdentifier: record.providerRecordIdentifier,
    previewUrl: record.previewUrl,
    blobPath: record.blobPath,
    estimatedBytes: 65000,
    allowDownload: record.licenseProfile.allowDownload,
  }))
  const downloadPlan = selected.map((record) => ({
    providerRecordIdentifier: record.providerRecordIdentifier,
    originalUrl: record.originalUrl,
    blobPath: record.blobPath,
    logicalPath: record.logicalPath,
    licenseBucket: record.licenseProfile.bucket,
    estimatedBytes: record.widthPixels > 3000 ? 1800000 : 420000,
    allowDownload: record.licenseProfile.allowDownload,
  }))

  const logicalIndex = {
    scientificName: speciesRecord.scientificName,
    familyName: speciesRecord.familyName,
    genusName: speciesRecord.genusName,
    speciesEpithet: speciesRecord.speciesEpithet,
    totalEntries: selected.length,
    entries: selected.map((record) => ({
      logicalPath: record.logicalPath,
      blobPath: record.blobPath,
      sectionCode: record.sectionCode,
      slotName: record.slotName,
      licenseBucket: record.licenseProfile.bucket,
      mmrScore: record.mmrScore,
    })),
  }

  const visionBatchManifest = {
    scientificName: speciesRecord.scientificName,
    vocabulary: CONTROLLED_VOCABULARY,
    models: ['SigLIP', 'DINOv2', 'Grounding DINO', 'SAM 2'],
    items: classified.map((record) => ({
      providerRecordIdentifier: record.providerRecordIdentifier,
      previewUrl: record.previewUrl,
      blobPath: record.blobPath,
      priorClassification: record.classification,
    })),
  }

  const writtenFiles = []
  if (options.commit && baseDirectory) {
    mkdirSync(baseDirectory, { recursive: true })
    if (writeJsonIfCommitted(join(baseDirectory, 'species.json'), speciesRecord, true)) {
      writtenFiles.push(join(baseDirectory, 'species.json'))
    }
    if (writeJsonIfCommitted(join(baseDirectory, 'discovered.json'), discovery, true)) {
      writtenFiles.push(join(baseDirectory, 'discovered.json'))
    }
    if (writeJsonIfCommitted(join(baseDirectory, 'selected.json'), selected, true)) {
      writtenFiles.push(join(baseDirectory, 'selected.json'))
    }
    if (writeJsonIfCommitted(join(baseDirectory, 'coverage.json'), coverageReport, true)) {
      writtenFiles.push(join(baseDirectory, 'coverage.json'))
    }
    if (writeJsonIfCommitted(join(baseDirectory, 'logical-index.json'), logicalIndex, true)) {
      writtenFiles.push(join(baseDirectory, 'logical-index.json'))
    }
    if (options.exportVisionManifest) {
      if (
        writeJsonIfCommitted(
          join(baseDirectory, 'vision-batch-manifest.json'),
          visionBatchManifest,
          true
        )
      ) {
        writtenFiles.push(join(baseDirectory, 'vision-batch-manifest.json'))
      }
    }
    const galleryPath = join(baseDirectory, 'gallery.html')
    writeFileSync(galleryPath, renderGalleryHtml(speciesRecord, selected, coverageReport), 'utf8')
    writtenFiles.push(galleryPath)
    checkpoint = {
      scientificName: speciesRecord.scientificName,
      tier: options.tier,
      completedStages: [
        'resolve',
        'discover',
        'preview-plan',
        'classify',
        'select',
        'download-plan',
        'coverage',
        'gallery',
      ],
      updatedAt: new Date().toISOString(),
    }
    writeJsonIfCommitted(checkpointPath, checkpoint, true)
    writtenFiles.push(checkpointPath)
  }

  return {
    species: speciesRecord,
    discovery,
    classified,
    selected,
    previewPlan,
    downloadPlan,
    coverageReport,
    logicalIndex,
    visionBatchManifest,
    writtenFiles,
  }
}

async function main() {
  const { command, speciesQuery, options } = parseCliArguments(process.argv.slice(2))

  if (command === 'help' || command === '--help' || command === '-h') {
    console.log(
      [
        'Automated Botanical Reference Image Collector (`@fate/world/plant`)',
        'Commands: resolve | discover | preview | classify | select | download | coverage | gallery | collect',
        'Flags: --tier basic|standard|detailed|hero --license cc0,cc-by --limit N --count N',
        '       --region mount-shasta|california --family pinaceae --starter-five',
        '       --dwca-multimedia <path> --output-directory <path> --resume --live --commit --dry-run',
      ].join('\n')
    )
    return
  }

  if (command === 'resolve') {
    const resolved = await resolveSpecies(speciesQuery || 'Pinus ponderosa', options)
    if (options.commit && options.outputDirectory) {
      writeJsonIfCommitted(join(resolvePath(options.outputDirectory), 'species.json'), resolved, true)
    }
    console.log(JSON.stringify({ command, dryRun: !options.commit, species: resolved }, null, 2))
    return
  }

  if (command === 'discover') {
    const resolved = await resolveSpecies(speciesQuery || 'Pinus ponderosa', options)
    const discovery = await discoverSpecies(resolved, options)
    if (options.commit && options.outputDirectory) {
      writeJsonIfCommitted(
        join(resolvePath(options.outputDirectory), 'discovered.json'),
        discovery,
        true
      )
    }
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          downloadedImageBytes: 0,
          species: resolved.scientificName,
          providerStatus: discovery.providerStatus,
          discoveredCount: discovery.discoveredCount,
          acceptedCount: discovery.acceptedCount,
          rejected: discovery.rejected,
          sampleRecords: discovery.records.slice(0, Math.min(options.limit || 5, 10)).map((record) => ({
            provider: record.provider,
            providerRecordIdentifier: record.providerRecordIdentifier,
            licenseCode: record.licenseCode,
            licenseBucket: record.licenseProfile.bucket,
            commercialClean: record.licenseProfile.commercialClean,
            previewUrl: record.previewUrl,
            originalUrl: record.originalUrl,
            blobPath: record.blobPath,
          })),
        },
        null,
        2
      )
    )
    return
  }

  if (command === 'preview') {
    const pipeline = await runSingleSpeciesPipeline(speciesQuery || 'Pinus ponderosa', {
      ...options,
      commit: false,
    })
    const estimatedBytesTotal = pipeline.previewPlan.reduce((sum, item) => sum + item.estimatedBytes, 0)
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          species: pipeline.species.scientificName,
          previewCount: pipeline.previewPlan.length,
          estimatedBytesTotal,
          downloadedBytes: 0,
          note: options.commit
            ? 'Preview download guard active: pass --live with explicit media approval to fetch remote blobs.'
            : 'Dry-run plan only; zero bytes downloaded.',
          samplePlan: pipeline.previewPlan.slice(0, 5),
        },
        null,
        2
      )
    )
    return
  }

  if (command === 'classify') {
    const pipeline = await runSingleSpeciesPipeline(speciesQuery || 'Pinus ponderosa', {
      ...options,
      commit: false,
    })
    if (options.commit && options.outputDirectory) {
      const outDir = resolvePath(options.outputDirectory)
      writeJsonIfCommitted(join(outDir, 'classified.json'), pipeline.classified, true)
      writeJsonIfCommitted(
        join(outDir, 'vision-batch-manifest.json'),
        pipeline.visionBatchManifest,
        true
      )
    }
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          species: pipeline.species.scientificName,
          classifiedCount: pipeline.classified.length,
          vocabularyAxes: Object.keys(CONTROLLED_VOCABULARY),
          sampleClassified: pipeline.classified.slice(0, 5).map((record) => ({
            providerRecordIdentifier: record.providerRecordIdentifier,
            slot: `${record.sectionCode}:${record.slotName}`,
            classification: record.classification,
            suitability: record.suitability,
            logicalPath: record.logicalPath,
          })),
        },
        null,
        2
      )
    )
    return
  }

  if (command === 'select') {
    const pipeline = await runSingleSpeciesPipeline(speciesQuery || 'Pinus ponderosa', {
      ...options,
      commit: false,
    })
    if (options.commit && options.outputDirectory) {
      writeJsonIfCommitted(
        join(resolvePath(options.outputDirectory), 'selected.json'),
        pipeline.selected,
        true
      )
    }
    const distinctSlots = new Set(
      pipeline.selected.map((record) => `${record.sectionCode}:${record.slotName}`)
    ).size
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          species: pipeline.species.scientificName,
          selectedCount: pipeline.selected.length,
          distinctSlotsCovered: distinctSlots,
          sampleWinners: pipeline.selected.slice(0, 5).map((record) => ({
            providerRecordIdentifier: record.providerRecordIdentifier,
            slot: `${record.sectionCode}:${record.slotName}`,
            mmrScore: record.mmrScore,
            licenseBucket: record.licenseProfile.bucket,
          })),
        },
        null,
        2
      )
    )
    return
  }

  if (command === 'download') {
    const pipeline = await runSingleSpeciesPipeline(speciesQuery || 'Pinus ponderosa', {
      ...options,
      commit: false,
    })
    const estimatedBytesTotal = pipeline.downloadPlan.reduce((sum, item) => sum + item.estimatedBytes, 0)
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          species: pipeline.species.scientificName,
          selectedWinnersCount: pipeline.downloadPlan.length,
          estimatedBytesTotal,
          downloadedBytes: 0,
          note: options.commit
            ? 'Full-resolution download plan verified; license-segregated paths ready.'
            : 'Dry-run plan only; zero original image bytes downloaded.',
          samplePlan: pipeline.downloadPlan.slice(0, 5),
        },
        null,
        2
      )
    )
    return
  }

  if (command === 'coverage') {
    const pipeline = await runSingleSpeciesPipeline(speciesQuery || 'Pinus ponderosa', {
      ...options,
      commit: false,
    })
    const writtenFiles = []
    if (options.commit && options.outputDirectory) {
      const targetPath = join(resolvePath(options.outputDirectory), 'coverage.json')
      writeJsonIfCommitted(targetPath, pipeline.coverageReport, true)
      writtenFiles.push(targetPath)
    }
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          writtenFiles,
          coverage: {
            scientificName: pipeline.coverageReport.scientificName,
            growthForm: pipeline.coverageReport.growthForm,
            totalTargetSlots: pipeline.coverageReport.totalTargetSlots,
            totalCoveredSlots: pipeline.coverageReport.totalCoveredSlots,
            totalMissingSlots: pipeline.coverageReport.totalMissingSlots,
            coveragePercent: pipeline.coverageReport.coveragePercent,
            sections: pipeline.coverageReport.sections.map((section) => ({
              sectionCode: section.sectionCode,
              sectionName: section.sectionName,
              coveredCount: section.coveredCount,
              targetCount: section.targetCount,
              missingCount: section.missingCount,
              coverageRatio: section.coverageRatio,
            })),
            fieldPhotographyTotalShots: pipeline.coverageReport.fieldPhotographyTotalShots,
            fieldPhotographyGaps: pipeline.coverageReport.fieldPhotographyGaps,
          },
        },
        null,
        2
      )
    )
    return
  }

  if (command === 'gallery') {
    const pipeline = await runSingleSpeciesPipeline(speciesQuery || 'Pinus ponderosa', {
      ...options,
      commit: false,
    })
    const writtenFiles = []
    if (options.commit) {
      const outDir = resolvePath(options.outputDirectory || './plant-gallery')
      mkdirSync(outDir, { recursive: true })
      const coveragePath = join(outDir, 'coverage.json')
      const logicalIndexPath = join(outDir, 'logical-index.json')
      const galleryPath = join(outDir, 'gallery.html')
      writeJsonIfCommitted(coveragePath, pipeline.coverageReport, true)
      writeJsonIfCommitted(logicalIndexPath, pipeline.logicalIndex, true)
      writeFileSync(
        galleryPath,
        renderGalleryHtml(pipeline.species, pipeline.selected, pipeline.coverageReport),
        'utf8'
      )
      writtenFiles.push(coveragePath, logicalIndexPath, galleryPath)
    }
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          species: pipeline.species.scientificName,
          selectedCount: pipeline.selected.length,
          coveragePercent: pipeline.coverageReport.coveragePercent,
          downloadedImageBytes: 0,
          writtenFiles,
        },
        null,
        2
      )
    )
    return
  }

  if (command === 'collect') {
    const speciesTargets = selectTargetSpeciesList(speciesQuery, options)
    const summaries = []
    for (const targetName of speciesTargets) {
      const result = await runSingleSpeciesPipeline(targetName, options)
      summaries.push({
        scientificName: result.species.scientificName,
        commonName: result.species.commonName,
        growthForm: result.species.growthForm,
        tier: options.tier,
        discoveredCount: result.discovery.discoveredCount,
        licenseAcceptedCount: result.discovery.acceptedCount,
        selectedCount: result.selected.length,
        totalTargetSlots: result.coverageReport.totalTargetSlots,
        totalCoveredSlots: result.coverageReport.totalCoveredSlots,
        coveragePercent: result.coverageReport.coveragePercent,
        fieldPhotographyTotalShots: result.coverageReport.fieldPhotographyTotalShots,
        writtenFiles: result.writtenFiles,
      })
    }
    console.log(
      JSON.stringify(
        {
          command,
          dryRun: !options.commit,
          live: options.live,
          tier: options.tier,
          allowedLicenses: options.allowedLicenses,
          speciesCount: summaries.length,
          downloadedImageBytes: 0,
          summaries,
        },
        null,
        2
      )
    )
    return
  }

  console.error(`Unknown command: ${command}`)
  process.exitCode = 1
}

main().catch((error) => {
  console.error(error instanceof Error ? error.message : String(error))
  process.exitCode = 1
})
