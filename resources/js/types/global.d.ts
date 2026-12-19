import type { User } from './';

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: {
            name: string;
            status?: string | null;
            auth: {
                user: User;
            };
        };
    }
}
