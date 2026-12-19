//! Builds iced_wgpu's render pipelines on this machine's GPU, without a
//! window: wgpu validates each pipeline against its shaders when it is
//! made, so a shader that reads a binding its layout doesn't give it
//! fails here instead of at Sango's startup. Skipped without a GPU.
#[test]
fn the_renderers_pipelines_validate_on_this_gpu() {
    use iced_wgpu::wgpu;
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let Ok(adapter) = futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
        eprintln!("no GPU adapter: skipped");
        return;
    };
    let (device, queue) =
        futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
    let errors = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = errors.clone();
    device.on_uncaptured_error(std::sync::Arc::new(move |e| sink.lock().unwrap().push(e.to_string())));
    let _engine = iced_wgpu::Engine::new(
        &adapter,
        device.clone(),
        queue,
        wgpu::TextureFormat::Rgba8Unorm,
        None,
        iced_wgpu::graphics::Shell::headless(),
    );
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let errors = errors.lock().unwrap();
    assert!(errors.is_empty(), "{errors:#?}");
}
