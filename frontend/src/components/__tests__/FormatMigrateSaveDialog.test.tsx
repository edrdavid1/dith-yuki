import { render, screen, fireEvent } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import FormatMigrateSaveDialog from '../FormatMigrateSaveDialog';

describe('FormatMigrateSaveDialog', () => {
  it('renders nothing when closed', () => {
    const { container } = render(
      <FormatMigrateSaveDialog isOpen={false} onChoice={vi.fn()} />
    );
    expect(container.querySelector('[data-testid="format-migrate-save-overlay"]')).toBeNull();
  });

  it('defaults primary action to Save as new file', () => {
    const onChoice = vi.fn();
    render(<FormatMigrateSaveDialog isOpen basename="shot.dyproj" onChoice={onChoice} />);
    const primary = screen.getByTestId('format-migrate-save-as');
    expect(primary).toHaveFocus();
    fireEvent.click(primary);
    expect(onChoice).toHaveBeenCalledWith('saveAs');
  });

  it('offers overwrite and cancel', () => {
    const onChoice = vi.fn();
    render(<FormatMigrateSaveDialog isOpen onChoice={onChoice} />);
    fireEvent.click(screen.getByRole('button', { name: 'Overwrite original' }));
    expect(onChoice).toHaveBeenCalledWith('overwrite');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onChoice).toHaveBeenCalledWith('cancel');
  });
});
