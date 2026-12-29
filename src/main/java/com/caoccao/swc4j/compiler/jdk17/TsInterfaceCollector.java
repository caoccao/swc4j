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

import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.ast.ts.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Optional;
import java.util.Set;

/**
 * Collects the members of the interfaces of the program. A property becomes a getter and a setter.
 */
public final class TsInterfaceCollector {
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new Ts interface collector.
     *
     * @param compiler the compiler
     */
    public TsInterfaceCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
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
     * Collect the interfaces of the program, whose types are registered already.
     *
     * @param declarations the declarations
     * @throws Swc4jByteCodeCompilerException if the type of a member cannot be resolved
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) throws Swc4jByteCodeCompilerException {
        List<JavaTypeInfo> typeInfos = new ArrayList<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl interfaceDecl && !interfaceDecl.isDeclare()) {
                JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                        declaration.getQualifiedName(interfaceDecl.getId().getSym()).replace('.', '/'));
                CompilationContext context = compiler.getMemory().getCompilationContext();
                TypeParameterScope typeParameterScope =
                        interfaceDecl.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
                compiler.getMemory().getScopedPackage().enterPackage(declaration.packageName());
                context.pushClass(typeInfo.getInternalName());
                context.pushTypeParameterScope(typeParameterScope);
                try {
                    processInterfaceDecl(interfaceDecl, typeInfo);
                } finally {
                    if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                        context.popTypeParameterScope();
                    }
                    context.popClass();
                    compiler.getMemory().getScopedPackage().exitScope();
                }
                typeInfos.add(typeInfo);
            }
        }
        // The inherited methods count, too, so all interfaces have to be complete
        for (JavaTypeInfo typeInfo : typeInfos) {
            registerFunctionalInterface(typeInfo);
        }
    }

    private void collectAbstractMethods(JavaTypeInfo typeInfo, List<MethodInfo> methodInfos) {
        if (typeInfo.isDeclaredInTypeScript()) {
            // An optional member has a default implementation
            typeInfo.getMethods().values().stream().flatMap(List::stream).filter(MethodInfo::isAbstract)
                    .filter(methodInfo -> !typeInfo.isOptionalMethod(methodInfo)).forEach(methodInfos::add);
            for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
                collectAbstractMethods(parentTypeInfo, methodInfos);
            }
        } else {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(
                    typeInfo.getInternalName().replace('/', '.'));
            if (clazz != null) {
                Arrays.stream(clazz.getMethods()).filter(method -> Modifier.isAbstract(method.getModifiers()))
                        .map(MemberResolver::toMethodInfo).forEach(methodInfos::add);
            }
        }
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private String getPropertyName(ISwc4jAstExpr key) throws Swc4jByteCodeCompilerException {
        String name = key instanceof Swc4jAstIdent ident ? ident.getSym()
                : key instanceof ISwc4jAstPropName propName ? AstUtils.extractPropertyName(propName) : null;
        if (name == null) {
            throw getException(key, "The name of an interface member has to be a constant: "
                    + AstUtils.getSourceText(compiler, key));
        }
        return name;
    }

    private String mapType(Optional<Swc4jAstTsTypeAnn> typeAnn, String defaultType)
            throws Swc4jByteCodeCompilerException {
        return typeAnn.isEmpty() ? defaultType
                : compiler.getTypeResolver().mapTsTypeToDescriptor(typeAnn.get().getTypeAnn());
    }

    private void processGetter(
            String name, Optional<Swc4jAstTsTypeAnn> typeAnn, boolean isOptional, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        String descriptor = mapType(typeAnn, ConstantJavaType.LJAVA_LANG_OBJECT);
        MethodInfo getter = new MethodInfo(
                JvmNameUtils.getGetterName(name, ConstantJavaType.ABBR_BOOLEAN.equals(descriptor)),
                "()" + descriptor, descriptor, false, false, true, MemberAccess.PUBLIC, new MethodInfo.Signature(
                null, false, compiler.getTypeResolver().extractGenericTypeInfo(typeAnn), List.of(), Set.of()));
        addMethod(typeInfo, getter.methodName(), getter, isOptional);
        typeInfo.addProperty(name, new PropertyInfo(getter, null));
    }

    private void processIndexSignature(Swc4jAstTsIndexSignature indexSignature, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        String keyType = ConstantJavaType.LJAVA_LANG_OBJECT;
        if (!indexSignature.getParams().isEmpty()
                && indexSignature.getParams().get(0) instanceof Swc4jAstBindingIdent bindingIdent) {
            keyType = mapType(bindingIdent.getTypeAnn(), keyType);
        }
        String valueType = mapType(indexSignature.getTypeAnn(), ConstantJavaType.LJAVA_LANG_OBJECT);
        addMethod(typeInfo, ConstantJavaMethod.METHOD_GET, new MethodInfo(ConstantJavaMethod.METHOD_GET,
                "(" + keyType + ")" + valueType, valueType, false, false, true, MemberAccess.PUBLIC), false);
        if (!indexSignature.isReadonly()) {
            addMethod(typeInfo, ConstantJavaMethod.METHOD_SET, new MethodInfo(ConstantJavaMethod.METHOD_SET,
                    "(" + keyType + valueType + ")V", ConstantJavaType.ABBR_VOID, false, false, true,
                    MemberAccess.PUBLIC), false);
        }
    }

    private void processInterfaceDecl(Swc4jAstTsInterfaceDecl interfaceDecl, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        for (Swc4jAstTsExprWithTypeArgs extendsExpr : interfaceDecl.getExtends()) {
            String qualifiedName = AstUtils.extractQualifiedName(extendsExpr.getExpr());
            JavaTypeInfo parentTypeInfo = compiler.getTypeResolver().resolveClass(extendsExpr, qualifiedName);
            if (!parentTypeInfo.isInterface()) {
                throw getException(extendsExpr, "Interface " + typeInfo.getAlias() + " cannot extend "
                        + parentTypeInfo.getAlias() + ", because it is not an interface");
            }
            typeInfo.addParentTypeInfo(parentTypeInfo);
        }
        for (ISwc4jAstTsTypeElement element : interfaceDecl.getBody().getBody()) {
            if (element instanceof Swc4jAstTsPropertySignature property) {
                String name = getPropertyName(property.getKey());
                processGetter(name, property.getTypeAnn(), property.isOptional(), typeInfo);
                if (!property.isReadonly()) {
                    processSetter(name, property.getTypeAnn(), property.isOptional(), typeInfo);
                }
            } else if (element instanceof Swc4jAstTsMethodSignature method) {
                processSignature(getPropertyName(method.getKey()), method.getTypeParams(), method.getParams(),
                        method.getTypeAnn(), ConstantJavaType.ABBR_VOID, method.isOptional(), typeInfo);
            } else if (element instanceof Swc4jAstTsGetterSignature getter) {
                processGetter(getPropertyName(getter.getKey()), getter.getTypeAnn(), false, typeInfo);
            } else if (element instanceof Swc4jAstTsSetterSignature setter) {
                processSetter(getPropertyName(setter.getKey()), compiler.getTypeResolver().getTypeAnn(
                        (ISwc4jAstPat) setter.getParam()), false, typeInfo);
            } else if (element instanceof Swc4jAstTsIndexSignature indexSignature) {
                processIndexSignature(indexSignature, typeInfo);
            } else if (element instanceof Swc4jAstTsCallSignatureDecl callSignature) {
                processSignature("call", callSignature.getTypeParams(), callSignature.getParams(),
                        callSignature.getTypeAnn(), ConstantJavaType.ABBR_VOID, false, typeInfo);
            } else if (element instanceof Swc4jAstTsConstructSignatureDecl constructSignature) {
                processSignature("create", constructSignature.getTypeParams(), constructSignature.getParams(),
                        constructSignature.getTypeAnn(), ConstantJavaType.LJAVA_LANG_OBJECT, false, typeInfo);
            }
        }
    }

    private void processSetter(
            String name, Optional<Swc4jAstTsTypeAnn> typeAnn, boolean isOptional, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        MethodInfo setter = new MethodInfo(JvmNameUtils.getSetterName(name),
                "(" + mapType(typeAnn, ConstantJavaType.LJAVA_LANG_OBJECT) + ")V", ConstantJavaType.ABBR_VOID,
                false, false, true, MemberAccess.PUBLIC);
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
            for (MethodInfo methodInfo : MethodSignatureUtils.getSignatures(compiler, JvmNameUtils.encode(name), pats,
                    returnTypeInfo, false, true, MemberAccess.PUBLIC, isReturningThis)) {
                addMethod(typeInfo, name, methodInfo, isOptional && methodInfo.isAbstract());
            }
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
    }

    /**
     * Register an interface with one method as a functional interface, so that a function can be its value.
     */
    private void registerFunctionalInterface(JavaTypeInfo typeInfo) {
        List<MethodInfo> methodInfos = new ArrayList<>();
        collectAbstractMethods(typeInfo, methodInfos);
        if (methodInfos.size() == 1) {
            MethodInfo methodInfo = methodInfos.get(0);
            compiler.getMemory().getScopedFunctionalInterfaceRegistry().register(
                    typeInfo.getInternalName(), methodInfo.methodName(),
                    ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()), methodInfo.returnType(),
                    methodInfo.isVarArgs());
        }
    }
}
