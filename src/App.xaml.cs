using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;

namespace FrameTempo;

public partial class App : Application
{
    protected override void OnStartup(StartupEventArgs e)
    {
        // Sem dispositivo Direct3D próprio, a janela usa bem menos RAM e o RTSS não a trata como jogo.
        RenderOptions.ProcessRenderMode = RenderMode.SoftwareOnly;
        base.OnStartup(e);
    }
}
