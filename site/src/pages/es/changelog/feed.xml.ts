import type { APIRoute } from 'astro';
import { buildFeed } from '../../../lib/feed';

export const GET: APIRoute = () =>
  new Response(buildFeed('es', import.meta.env.BASE_URL.replace(/\/$/, '')), { headers: { 'Content-Type': 'application/atom+xml; charset=utf-8' } });
