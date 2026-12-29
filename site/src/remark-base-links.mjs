// Markdown links are written site-absolute ("/hub/run/"). Astro does not add
// `base` to them, so when the site is served under a sub-path (GitHub Pages:
// /<repo>/), prefix it here. The same goes for `href` on a component in MDX
// (<LinkCard href="/hub/run/" />).
export function remarkBaseLinks(base) {
	const prefix = base.replace(/\/$/, '');
	return () => (tree) => {
		if (!prefix) return;
		const withBase = (url) =>
			typeof url === 'string' &&
			url.startsWith('/') &&
			!url.startsWith('//') &&
			!url.startsWith(prefix + '/')
				? prefix + url
				: url;
		const visit = (node) => {
			if (node.type === 'link') node.url = withBase(node.url);
			if (node.type === 'mdxJsxFlowElement' || node.type === 'mdxJsxTextElement') {
				for (const attr of node.attributes) {
					if (attr.type === 'mdxJsxAttribute' && attr.name === 'href') attr.value = withBase(attr.value);
				}
			}
			if (node.children) node.children.forEach(visit);
		};
		visit(tree);
	};
}
