export interface SpringState {
	position: number
	velocity: number
}

export interface SpringConfig {
	stiffness: number
	damping: number
	mass: number
}

export const LIQUID_LENS_SPRING: SpringConfig = {
	stiffness: 340,
	damping: 24,
	mass: 0.85,
}

/**
 * Advances a 1D damped harmonic spring toward `target` using clamped substeps
 * so frame drops never cause numerical overshoot.
 */
export function stepSpring(
	state: SpringState,
	target: number,
	dtSeconds: number,
	config: SpringConfig = LIQUID_LENS_SPRING,
): SpringState {
	const clampedDt = Math.min(Math.max(dtSeconds, 0.001), 0.032)
	const steps = clampedDt > 0.016 ? 2 : 1
	const h = clampedDt / steps

	let { position, velocity } = state
	for (let i = 0; i < steps; i++) {
		const displacement = position - target
		const acceleration =
			(-config.stiffness * displacement - config.damping * velocity) / config.mass
		velocity += acceleration * h
		position += velocity * h
	}

	return { position, velocity }
}

/**
 * Area-preserving viscous droplet stretch aligned along vertical travel.
 */
export function computeViscousStretch(velocityPxPerSec: number): {
	scaleX: number
	scaleY: number
} {
	const stretch = Math.min(0.28, Math.abs(velocityPxPerSec) * 0.00045)
	const scaleY = 1 + stretch
	const scaleX = 1 / Math.sqrt(scaleY)
	return { scaleX, scaleY }
}
