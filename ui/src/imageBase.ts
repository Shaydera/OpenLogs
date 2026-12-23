import { BUNDLES_IMAGES } from './build';

export const IMAGE_BASE = BUNDLES_IMAGES ? `${import.meta.env.BASE_URL}images/` : 'https://wow.zamimg.com/images/wow/';

/** The URL of a path from `imagePaths.ts`. */
export const imageUrl = (path: string): string => `${IMAGE_BASE}${path.split('/').map(encodeURIComponent).join('/')}`;
