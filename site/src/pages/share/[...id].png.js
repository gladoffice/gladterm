import { card } from '../../lib/artwork';
import { shared, shareId } from '../../lib/pages';

export function getStaticPaths() {
  return shared.map((page) => ({
    params: { id: shareId(page) },
    props: { page },
  }));
}
export async function GET({ props }) {
  return new Response(await card(props.page), { headers: { 'Content-Type': 'image/png' } });
}
