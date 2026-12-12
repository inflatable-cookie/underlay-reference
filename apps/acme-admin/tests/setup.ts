/**
 * Browser mocks and cleanup for component tests that opt into jsdom.
 */

import "@testing-library/svelte/vitest";

// Mock window.matchMedia for components that use media queries
Object.defineProperty(window, "matchMedia", {
	writable: true,
	value: (query: string) => ({
		matches: false,
		media: query,
		onchange: null,
		addListener: () => {},
		removeListener: () => {},
		addEventListener: () => {},
		removeEventListener: () => {},
		dispatchEvent: () => false,
	}),
});

// Mock IntersectionObserver for lazy-loading components
class MockIntersectionObserver implements IntersectionObserver {
	readonly root: Element | null = null;
	readonly scrollMargin = "0px";
	readonly rootMargin: string = "";
	readonly thresholds: ReadonlyArray<number> = [];

	disconnect() {}
	observe() {}
	takeRecords(): IntersectionObserverEntry[] {
		return [];
	}
	unobserve() {}
}

Object.defineProperty(window, "IntersectionObserver", {
	writable: true,
	value: MockIntersectionObserver,
});

// Mock ResizeObserver for responsive components
class MockResizeObserver implements ResizeObserver {
	disconnect() {}
	observe() {}
	unobserve() {}
}

Object.defineProperty(window, "ResizeObserver", {
	writable: true,
	value: MockResizeObserver,
});
