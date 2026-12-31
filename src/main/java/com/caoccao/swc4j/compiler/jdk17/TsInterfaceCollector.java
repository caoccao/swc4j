/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstClassDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.ast.ts.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.FunctionApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.HeritageUtils;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

/**
 * Collects the members of the interfaces of the program. A property becomes a getter and a setter.
 */
public final class TsInterfaceCollector {
    private final AccessorNameResolver accessorNameResolver;
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new Ts interface collector.
     *
     * @param compiler the compiler
     */
    public TsInterfaceCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
        accessorNameResolver = new AccessorNameResolver(compiler);
    }

    /**
     * Add a method, unless the interface has the same one already.
     */
    private static void addMethod(JavaTypeInfo typeInfo, String name, MethodInfo methodInfo, boolean isOptional) {
        if (typeInfo.getMethodOverloads(name).stream()
                .noneMatch(otherMethodInfo -> otherMethodInfo.descriptor().equals(methodInfo.descriptor()))) {
            typeInfo.addMethod(name, methodInfo);
            if (isOptional) {
                typeInfo.addOptionalMethod(methodInfo);
            }
        }
    }

    /**
     * Create the getter of a property.
     *
     * @param name       the name of the property
     * @param type       the type of the property
     * @param isAbstract true if the getter has no body
     * @param access     the access
     * @return the getter
     */
    static MethodInfo ofGetter(
            String name, GenericTypeInfo.ElementType type, boolean isAbstract, MemberAccess access) {
        return new MethodInfo(
                JvmNameUtils.getGetterName(name, ConstantJavaType.ABBR_BOOLEAN.equals(type.type())),
                "()" + type.type(), type.type(), false, false, isAbstract, access, new MethodInfo.Signature(
                null, false, type.genericTypeInfo(), List.of(), Set.of(), List.of(), null));
    }

    /**
     * Create the setter of a property.
     *
     * @param name       the name of the property
     * @param type       the type of the property
     * @param isAbstract true if the setter has no body
     * @param access     the access
     * @return the setter
     */
    static MethodInfo ofSetter(
            String name, GenericTypeInfo.ElementType type, boolean isAbstract, MemberAccess access) {
        return new MethodInfo(JvmNameUtils.getSetterName(name), "(" + type.type() + ")V", ConstantJavaType.ABBR_VOID,
                false, false, isAbstract, access, new MethodInfo.Signature(null, false, null,
                Collections.singletonList(type.genericTypeInfo()), Set.of(), List.of(), null));
    }

    /**
     * Collect interfaces when all external dependencies are already available.
     *
     * @param declarations the declarations of the program
     * @throws Swc4jByteCodeCompilerException if the interface depends on an unresolved type
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) throws Swc4jByteCodeCompilerException {
        List<PendingInterface> pending = collectPendingInterfaces(declarations);
        if (!pending.isEmpty()) {
            var entry = pending.get(0);
            throw getException(entry.declaration.decl(), "Cannot resolve the members of " + entry.typeInfo.getAlias());
        }
    }

    /**
     * Collect the interfaces.
     *
     * @param declarations the declarations of the program
     * @return interfaces that still depend on unresolved members
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    List<PendingInterface> collectPendingInterfaces(List<DeclarationCollector.Declaration> declarations)
            throws Swc4jByteCodeCompilerException {
        Map<Swc4jAstTsInterfaceDecl, JavaTypeInfo> typeInfos = new LinkedHashMap<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl interfaceDecl && !interfaceDecl.isDeclare()) {
                typeInfos.put(interfaceDecl, compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                        declaration.getQualifiedName(interfaceDecl.getId().getSym()).replace('.', '/')));
            }
        }
        // The declaration of a parent can follow
        typeInfos.forEach((interfaceDecl, typeInfo) -> interfaceDecl.getTypeParams().ifPresent(
                typeParams -> typeInfo.getTypeParams().addAll(typeParams.getParams())));
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl interfaceDecl && typeInfos.containsKey(interfaceDecl)) {
                collectInterface(declaration, interfaceDecl, typeInfos.get(interfaceDecl), this::processParents);
            }
        }
        accessorNameResolver.clear();
        for (var declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstClassDecl clazz && clazz.getClazz().getSuperClass().isPresent()) {
                accessorNameResolver.reserveInheritedMethods(clazz.getClazz().getSuperClass().get());
            }
        }
        for (Swc4jAstTsInterfaceDecl interfaceDecl : typeInfos.keySet()) {
            accessorNameResolver.addInterface(interfaceDecl);
        }
        // The other steps follow the parents
        for (Map.Entry<Swc4jAstTsInterfaceDecl, JavaTypeInfo> entry : typeInfos.entrySet()) {
            ClassHierarchyUtils.checkHierarchy(compiler, entry.getKey(), entry.getValue());
        }
        Map<JavaTypeInfo, DeclarationCollector.Declaration> pendingInterfaces = new LinkedHashMap<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl interfaceDecl && typeInfos.containsKey(interfaceDecl)) {
                pendingInterfaces.put(typeInfos.get(interfaceDecl), declaration);
            }
        }
        List<PendingInterface> ordered = new ArrayList<>();
        for (JavaTypeInfo typeInfo : typeInfos.values()) {
            collectMembers(typeInfo, pendingInterfaces, ordered);
        }
        // Resolve forward references between interfaces before waiting on other declarations.
        boolean progress;
        do {
            progress = false;
            var iterator = ordered.iterator();
            while (iterator.hasNext()) {
                var entry = iterator.next();
                int count = entry.remaining();
                if (collectPending(entry)) {
                    iterator.remove();
                    progress = true;
                } else if (entry.remaining() < count) {
                    progress = true;
                }
            }
        } while (progress && !ordered.isEmpty());
        return ordered;
    }

    /**
     * Collect the methods that an implementation of an interface has to have. A method that several interfaces declare is
     * one method, and every object has the public methods of {@link Object}.
     */
    private void collectAbstractMethods(JavaTypeInfo typeInfo, Map<String, MethodInfo> methodInfos) {
        List<MethodInfo> declaredMethodInfos = new ArrayList<>();
        if (typeInfo.isDeclaredInTypeScript()) {
            // An optional member has a default implementation
            typeInfo.getMethods().values().stream().flatMap(List::stream).filter(MethodInfo::isAbstract)
                    .filter(methodInfo -> !typeInfo.isOptionalMethod(methodInfo)).forEach(declaredMethodInfos::add);
        } else {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(
                    typeInfo.getInternalName().replace('/', '.'));
            if (clazz != null) {
                Arrays.stream(clazz.getMethods()).filter(method -> Modifier.isAbstract(method.getModifiers())
                                && !FunctionApiUtils.isObjectMethod(method))
                        .map(MemberResolver::toMethodInfo).forEach(declaredMethodInfos::add);
            }
        }
        for (MethodInfo methodInfo : declaredMethodInfos) {
            // The methods of the interface itself go before the ones of its parents
            methodInfos.putIfAbsent(methodInfo.methodName() + methodInfo.getParameterDescriptor(), methodInfo);
        }
        if (typeInfo.isDeclaredInTypeScript()) {
            for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
                collectAbstractMethods(parentTypeInfo, methodInfos);
            }
        }
    }

    private void collectInterface(
            DeclarationCollector.Declaration declaration,
            Swc4jAstTsInterfaceDecl interfaceDecl,
            JavaTypeInfo typeInfo,
            InterfaceStep step) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope =
                interfaceDecl.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        compiler.getMemory().getScopedPackage().enterPackage(declaration.packageName());
        context.pushClass(typeInfo.getInternalName());
        context.pushTypeParameterScope(typeParameterScope);
        try {
            step.process(interfaceDecl, typeInfo);
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
            context.popClass();
            compiler.getMemory().getScopedPackage().exitScope();
        }
    }

    /**
     * Collect the members of an interface after the ones of its parents, whose accessors have their names already.
     */
    private void collectMembers(
            JavaTypeInfo typeInfo, Map<JavaTypeInfo, DeclarationCollector.Declaration> pendingInterfaces,
            List<PendingInterface> ordered)
            throws Swc4jByteCodeCompilerException {
        DeclarationCollector.Declaration declaration = pendingInterfaces.remove(typeInfo);
        if (declaration != null) {
            for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
                collectMembers(parentTypeInfo, pendingInterfaces, ordered);
            }
            collectInterface(declaration, (Swc4jAstTsInterfaceDecl) declaration.decl(), typeInfo, (decl, owner) -> {
                var elements = new LinkedHashMap<ISwc4jAstTsTypeElement, String>();
                for (var element : decl.getBody().getBody()) {
                    String name = getMemberName(element);
                    if (name != null) {
                        owner.getPendingMethods().add(name);
                    }
                    elements.put(element, name);
                }
                owner.setPendingDeclarations(!decl.getExtends().isEmpty());
                ordered.add(new PendingInterface(declaration, owner, new ArrayList<>(decl.getExtends()), elements));
            });
        }
    }

    private String getMemberName(ISwc4jAstTsTypeElement element) throws Swc4jByteCodeCompilerException {
        if (element instanceof Swc4jAstTsMethodSignature method) {
            return AstUtils.extractSignatureName(compiler, method.getKey());
        }
        if (element instanceof Swc4jAstTsPropertySignature property) {
            return AstUtils.extractSignatureName(compiler, property.getKey());
        }
        if (element instanceof Swc4jAstTsGetterSignature getter) {
            return AstUtils.extractSignatureName(compiler, getter.getKey());
        }
        if (element instanceof Swc4jAstTsSetterSignature setter) {
            return AstUtils.extractSignatureName(compiler, setter.getKey());
        }
        return null;
    }

    /** Retry only the signatures whose dependencies were unavailable in an earlier round. */
    boolean collectPending(PendingInterface entry) throws Swc4jByteCodeCompilerException {
        collectInterface(entry.declaration, (Swc4jAstTsInterfaceDecl) entry.declaration.decl(), entry.typeInfo,
                (decl, typeInfo) -> {
                    var parents = entry.parents.iterator();
                    while (parents.hasNext()) {
                        var parent = parents.next();
                        try {
                            var name = AstUtils.extractQualifiedName(parent.getExpr());
                            HeritageUtils.setInterfaceArguments(compiler, typeInfo, parent,
                                    compiler.getTypeResolver().resolveClass(parent, name));
                            parents.remove();
                        } catch (PendingTypeException ignored) {
                            // A parent argument can refer to a field or a module constant.
                        }
                    }
                    typeInfo.setPendingDeclarations(!entry.parents.isEmpty()
                            || typeInfo.getParentTypeInfos().stream().anyMatch(JavaTypeInfo::hasPendingDeclarations));
                    var iterator = entry.elements.entrySet().iterator();
                    while (iterator.hasNext()) {
                        var element = iterator.next();
                        try {
                            processMember(element.getKey(), element.getValue(), typeInfo);
                            typeInfo.getPendingMethods().remove(element.getValue());
                            iterator.remove();
                        } catch (PendingTypeException ignored) {
                            // Continue with independent signatures, including those of the same interface.
                        }
                    }
                });
        if (entry.remaining() != 0 || entry.typeInfo.hasPendingDeclarations() || entry.typeInfo.getParentTypeInfos().stream()
                .anyMatch(parent -> !parent.getPendingMethods().isEmpty())) {
            return false;
        }
        HeritageUtils.checkAncestors(compiler, entry.declaration.decl(), entry.typeInfo, new HashMap<>(), Map.of());
        registerFunctionalInterface(entry.typeInfo);
        return true;
    }

    record PendingInterface(DeclarationCollector.Declaration declaration, JavaTypeInfo typeInfo,
                            List<Swc4jAstTsExprWithTypeArgs> parents, Map<ISwc4jAstTsTypeElement, String> elements) {
        int remaining() {
            return parents.size() + elements.size();
        }
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private GenericTypeInfo.ElementType mapType(Optional<Swc4jAstTsTypeAnn> typeAnn, boolean isOptional)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType type = compiler.getTypeResolver().toValueType(typeAnn);
        // An optional property can be undefined
        if (!isOptional) {
            return type;
        }
        var optional = compiler.getTypeResolver().toOptionalType(type);
        if (compiler.getTypeResolver().isNullable(typeAnn)) {
            return optional;
        }
        var info = optional.genericTypeInfo();
        return optional.withTypeInfo((info == null ? GenericTypeInfo.ofClass(List.of()) : info).withUndefined());
    }

    private void processGetter(
            String name,
            Optional<Swc4jAstTsTypeAnn> typeAnn,
            boolean isOptional,
            JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        MethodInfo getter = ofGetter(name, mapType(typeAnn, isOptional), true, MemberAccess.PUBLIC);
        getter = getter.withName(accessorNameResolver.getName(typeInfo, name, getter.methodName(), true));
        addMethod(typeInfo, getter.methodName(), getter, isOptional);
        typeInfo.addProperty(name, new PropertyInfo(getter, null));
    }

    private void processIndexSignature(Swc4jAstTsIndexSignature indexSignature, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        Optional<Swc4jAstTsTypeAnn> keyTypeAnn = !indexSignature.getParams().isEmpty()
                && indexSignature.getParams().get(0) instanceof Swc4jAstBindingIdent bindingIdent
                ? bindingIdent.getTypeAnn() : Optional.empty();
        String keyType = mapType(keyTypeAnn, false).type();
        GenericTypeInfo.ElementType valueType = mapType(indexSignature.getTypeAnn(), false);
        MethodInfo getter = new MethodInfo(ConstantJavaMethod.METHOD_GET, "(" + keyType + ")" + valueType.type(),
                valueType.type(), false, false, true, MemberAccess.PUBLIC, new MethodInfo.Signature(
                null, false, valueType.genericTypeInfo(), List.of(), Set.of(), List.of(), null));
        addMethod(typeInfo, getter.methodName(), getter, false);
        MethodInfo setter = null;
        if (!indexSignature.isReadonly()) {
            setter = new MethodInfo(ConstantJavaMethod.METHOD_SET, "(" + keyType + valueType.type() + ")V",
                    ConstantJavaType.ABBR_VOID, false, false, true, MemberAccess.PUBLIC);
            addMethod(typeInfo, setter.methodName(), setter, false);
        }
        typeInfo.addProperty(JavaTypeInfo.INDEX_PROPERTY, new PropertyInfo(getter, setter));
    }

    private void processMember(ISwc4jAstTsTypeElement element, String name, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        if (element instanceof Swc4jAstTsPropertySignature property) {
            processGetter(name, property.getTypeAnn(), property.isOptional(), typeInfo);
            if (!property.isReadonly()) {
                processSetter(name, property.getTypeAnn(), property.isOptional(), typeInfo);
            }
        } else if (element instanceof Swc4jAstTsMethodSignature method) {
            processSignature(name, method.getTypeParams(), method.getParams(),
                    method.getTypeAnn(), ConstantJavaType.ABBR_VOID, method.isOptional(), typeInfo);
        } else if (element instanceof Swc4jAstTsGetterSignature getter) {
            processGetter(name, getter.getTypeAnn(), false, typeInfo);
        } else if (element instanceof Swc4jAstTsSetterSignature setter) {
            processSetter(name, compiler.getTypeResolver().getTypeAnn(
                    (ISwc4jAstPat) setter.getParam()), false, typeInfo);
        } else if (element instanceof Swc4jAstTsIndexSignature indexSignature) {
            processIndexSignature(indexSignature, typeInfo);
        } else if (element instanceof Swc4jAstTsCallSignatureDecl callSignature) {
            typeInfo.setFunction(true);
            processSignature("call", callSignature.getTypeParams(), callSignature.getParams(),
                    callSignature.getTypeAnn(), ConstantJavaType.ABBR_VOID, false, typeInfo);
        } else if (element instanceof Swc4jAstTsConstructSignatureDecl constructSignature) {
            processSignature("create", constructSignature.getTypeParams(), constructSignature.getParams(),
                    constructSignature.getTypeAnn(), ConstantJavaType.LJAVA_LANG_OBJECT, false, typeInfo);
        }
    }

    private void processParents(Swc4jAstTsInterfaceDecl interfaceDecl, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        for (Swc4jAstTsExprWithTypeArgs extendsExpr : interfaceDecl.getExtends()) {
            String qualifiedName = AstUtils.extractQualifiedName(extendsExpr.getExpr());
            JavaTypeInfo parentTypeInfo = compiler.getTypeResolver().resolveClass(extendsExpr, qualifiedName);
            if (!parentTypeInfo.isInterface()) {
                throw getException(extendsExpr, "Interface " + typeInfo.getAlias() + " cannot extend "
                        + parentTypeInfo.getAlias() + ", because it is not an interface");
            }
            HeritageUtils.registerInterface(compiler, typeInfo, extendsExpr, parentTypeInfo);
        }
    }

    private void processSetter(
            String name,
            Optional<Swc4jAstTsTypeAnn> typeAnn,
            boolean isOptional,
            JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        MethodInfo setter = ofSetter(name, mapType(typeAnn, isOptional), true, MemberAccess.PUBLIC);
        setter = setter.withName(accessorNameResolver.getName(typeInfo, name, setter.methodName(), false));
        addMethod(typeInfo, setter.methodName(), setter, isOptional);
        typeInfo.addProperty(name, new PropertyInfo(null, setter));
    }

    /**
     * Collect a method. The overloads for optional parameters are default methods.
     */
    private void processSignature(
            String name,
            Optional<Swc4jAstTsTypeParamDecl> typeParams,
            List<ISwc4jAstTsFnParam> params,
            Optional<Swc4jAstTsTypeAnn> typeAnn,
            String defaultReturnType,
            boolean isOptional,
            JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope = typeParams.map(TypeParameterScope::fromDecl).orElse(null);
        context.pushTypeParameterScope(typeParameterScope);
        try {
            ReturnTypeInfo returnTypeInfo = typeAnn.isPresent()
                    ? compiler.getTypeResolver().analyzeReturnTypeFromAnnotation(typeAnn.get())
                    : compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(defaultReturnType);
            boolean isReturningThis = typeAnn.isPresent() && typeAnn.get().getTypeAnn() instanceof Swc4jAstTsThisType;
            List<ISwc4jAstPat> pats = params.stream().map(ISwc4jAstPat.class::cast).toList();
            String jvmName = accessorNameResolver.getMethodName(typeInfo, name, pats);
            for (MethodInfo methodInfo : MethodSignatureUtils.getSignatures(compiler, jvmName, pats,
                    returnTypeInfo, false, true, MemberAccess.PUBLIC, isReturningThis, typeParams, typeAnn)) {
                addMethod(typeInfo, name, methodInfo, isOptional && methodInfo.isAbstract());
            }
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
    }

    private boolean isAccessor(JavaTypeInfo typeInfo, MethodInfo method) {
        return typeInfo.getProperties().values().stream().anyMatch(property ->
                method.equals(property.getter()) || method.equals(property.setter()))
                || typeInfo.getParentTypeInfos().stream().anyMatch(parent -> isAccessor(parent, method));
    }

    private void registerFunctionalInterface(JavaTypeInfo typeInfo) {
        Map<String, MethodInfo> methodInfos = new LinkedHashMap<>();
        collectAbstractMethods(typeInfo, methodInfos);
        if (methodInfos.size() == 1) {
            MethodInfo methodInfo = methodInfos.values().iterator().next();
            if (isAccessor(typeInfo, methodInfo)) {
                return;
            }
            compiler.getMemory().getScopedFunctionalInterfaceRegistry().register(
                    typeInfo.getInternalName(), methodInfo.methodName(),
                    ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()), methodInfo.returnType(),
                    methodInfo.isVarArgs());
        }
    }

    @FunctionalInterface
    private interface InterfaceStep {
        void process(Swc4jAstTsInterfaceDecl interfaceDecl, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException;
    }
}
