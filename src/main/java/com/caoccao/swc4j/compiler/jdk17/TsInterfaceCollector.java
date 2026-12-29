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
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;
import com.caoccao.swc4j.utils.StringUtils;

import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Optional;

/**
 * Collects interface declarations and registers them in the scoped type registries.
 * This allows interfaces to reference each other within the same compilation unit.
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

    private static void addMethod(JavaTypeInfo typeInfo, MethodInfo methodInfo, boolean isOptional) {
        // Different types can erase to the same descriptor
        if (typeInfo.getMethodOverloads(methodInfo.methodName()).stream()
                .noneMatch(otherMethodInfo -> otherMethodInfo.descriptor().equals(methodInfo.descriptor()))) {
            typeInfo.addMethod(methodInfo.methodName(), methodInfo);
            if (isOptional) {
                typeInfo.addOptionalMethod(methodInfo);
            }
        }
    }

    /**
     * Collect the methods of the interfaces of a program, whose types are registered already.
     *
     * @param declarations the declarations
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) throws Swc4jByteCodeCompilerException {
        List<JavaTypeInfo> typeInfos = new ArrayList<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl interfaceDecl && !interfaceDecl.isDeclare()) {
                JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                        declaration.getQualifiedName(interfaceDecl.getId().getSym()).replace('.', '/'));
                compiler.getMemory().getScopedPackage().enterPackage(declaration.packageName());
                try {
                    processInterfaceDecl(interfaceDecl, typeInfo);
                } finally {
                    compiler.getMemory().getScopedPackage().exitScope();
                }
                typeInfos.add(typeInfo);
            }
        }
        for (JavaTypeInfo typeInfo : typeInfos) {
            registerFunctionalInterface(typeInfo);
        }
    }

    private void collectMethods(JavaTypeInfo typeInfo, List<MethodInfo> methodInfos) {
        if (typeInfo.isDeclaredInTypeScript()) {
            typeInfo.getMethods().values().stream().flatMap(List::stream)
                    .filter(methodInfo -> !typeInfo.isOptionalMethod(methodInfo)).forEach(methodInfos::add);
            for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
                collectMethods(parentTypeInfo, methodInfos);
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

    /**
     * Gets the getter method name following Java naming conventions.
     *
     * @param propName   the property name
     * @param descriptor the type descriptor
     * @return the getter method name
     */
    private String getGetterName(String propName, String descriptor) {
        if (ConstantJavaType.ABBR_BOOLEAN.equals(descriptor)) {
            // Boolean: use 'is' prefix unless already prefixed
            if (propName.startsWith("is") || propName.startsWith("has") || propName.startsWith("can")) {
                return propName;
            }
            return "is" + StringUtils.capitalize(propName);
        }
        return ConstantJavaMethod.METHOD_GET + StringUtils.capitalize(propName);
    }

    /**
     * Extracts property name from a key expression.
     *
     * @param key the key expression
     * @return the property name
     */
    private String getPropertyName(ISwc4jAstExpr key) {
        if (key instanceof Swc4jAstIdent ident) {
            return ident.getSym();
        }
        return key.toString();
    }

    /**
     * Processes an explicit getter signature and registers it in the JavaTypeInfo.
     *
     * @param getter   the getter signature
     * @param typeInfo the JavaTypeInfo to register the method in
     */
    private void processGetterSignature(Swc4jAstTsGetterSignature getter, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        String propName = getPropertyName(getter.getKey());

        // Get type descriptor
        String descriptor = ConstantJavaType.LJAVA_LANG_OBJECT; // Default
        if (getter.getTypeAnn().isPresent()) {
            descriptor = compiler.getTypeResolver().mapTsTypeToDescriptor(getter.getTypeAnn().get().getTypeAnn());
        }

        // Register getter method
        String getterName = getGetterName(propName, descriptor);
        String getterDescriptor = "()" + descriptor;
        MethodInfo getterInfo = new MethodInfo(getterName, getterDescriptor, descriptor, false, false, true, MemberAccess.PUBLIC);
        addMethod(typeInfo, getterInfo, false);
    }

    /**
     * Processes an index signature and registers get/set methods in the JavaTypeInfo.
     * Index signatures like {@code [key: string]: number} are translated to:
     * - {@code Object get(String key)} - getter method
     * - {@code void set(String key, double value)} - setter method (if not readonly)
     *
     * @param indexSig the index signature
     * @param typeInfo the JavaTypeInfo to register the methods in
     */
    private void processIndexSignature(Swc4jAstTsIndexSignature indexSig, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        // Get key type from params (first parameter)
        String keyDescriptor = ConstantJavaType.LJAVA_LANG_OBJECT; // Default
        if (!indexSig.getParams().isEmpty()) {
            ISwc4jAstTsFnParam param = indexSig.getParams().get(0);
            if (param instanceof Swc4jAstBindingIdent bindingIdent) {
                if (bindingIdent.getTypeAnn().isPresent()) {
                    keyDescriptor = compiler.getTypeResolver().mapTsTypeToDescriptor(
                            bindingIdent.getTypeAnn().get().getTypeAnn());
                }
            }
        }

        // Get value type from typeAnn
        String valueDescriptor = ConstantJavaType.LJAVA_LANG_OBJECT; // Default
        if (indexSig.getTypeAnn().isPresent()) {
            valueDescriptor = compiler.getTypeResolver().mapTsTypeToDescriptor(
                    indexSig.getTypeAnn().get().getTypeAnn());
        }

        // Register getter method: get(KeyType key): ValueType
        String getterDescriptor = "(" + keyDescriptor + ")" + valueDescriptor;
        MethodInfo getterInfo = new MethodInfo(ConstantJavaMethod.METHOD_GET, getterDescriptor, valueDescriptor, false, false, true, MemberAccess.PUBLIC);
        addMethod(typeInfo, getterInfo, false);

        // Register setter method (if not readonly): set(KeyType key, ValueType value): void
        if (!indexSig.isReadonly()) {
            String setterDescriptor = "(" + keyDescriptor + valueDescriptor + ")V";
            MethodInfo setterInfo = new MethodInfo(ConstantJavaMethod.METHOD_SET, setterDescriptor, ConstantJavaType.ABBR_VOID, false, false, true, MemberAccess.PUBLIC);
            addMethod(typeInfo, setterInfo, false);
        }
    }

    private void processInterfaceDecl(Swc4jAstTsInterfaceDecl interfaceDecl, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        // Process extends clause
        for (Swc4jAstTsExprWithTypeArgs extendsExpr : interfaceDecl.getExtends()) {
            JavaTypeInfo parentInfo = resolveParentTypeInfo(extendsExpr.getExpr());
            if (parentInfo != null) {
                typeInfo.addParentTypeInfo(parentInfo);
            }
        }

        // Push the type parameters so that a bare type parameter erases the same way it does when
        // the interface bytecode is generated, instead of being mapped to a class named after it.
        // TsInterfaceDeclProcessor erases every type parameter to Object, bounds included, so the
        // scope is built without constraints to stay in sync with it.
        TypeParameterScope typeParamScope = null;
        if (interfaceDecl.getTypeParams().isPresent()) {
            typeParamScope = new TypeParameterScope();
            for (Swc4jAstTsTypeParam typeParam : interfaceDecl.getTypeParams().get().getParams()) {
                typeParamScope.addTypeParameter(typeParam.getName().getSym(), null);
            }
        }
        if (typeParamScope != null) {
            compiler.getMemory().getCompilationContext().pushTypeParameterScope(typeParamScope);
        }
        try {
            // Process body members and register methods
            for (ISwc4jAstTsTypeElement element : interfaceDecl.getBody().getBody()) {
                if (element instanceof Swc4jAstTsPropertySignature prop) {
                    processPropertySignature(prop, typeInfo);
                } else if (element instanceof Swc4jAstTsMethodSignature method) {
                    processMethodSignature(method, typeInfo);
                } else if (element instanceof Swc4jAstTsGetterSignature getter) {
                    processGetterSignature(getter, typeInfo);
                } else if (element instanceof Swc4jAstTsSetterSignature setter) {
                    processSetterSignature(setter, typeInfo);
                } else if (element instanceof Swc4jAstTsIndexSignature indexSig) {
                    processIndexSignature(indexSig, typeInfo);
                } else if (element instanceof Swc4jAstTsCallSignatureDecl callSig) {
                    processSignature("call", callSig.getParams(), callSig.getTypeAnn(),
                            ConstantJavaType.ABBR_VOID, false, typeInfo);
                } else if (element instanceof Swc4jAstTsConstructSignatureDecl constructSig) {
                    processSignature("create", constructSig.getParams(), constructSig.getTypeAnn(),
                            ConstantJavaType.LJAVA_LANG_OBJECT, false, typeInfo);
                }
            }
        } finally {
            if (typeParamScope != null) {
                compiler.getMemory().getCompilationContext().popTypeParameterScope();
            }
        }

    }

    /**
     * Processes a method signature and registers it in the JavaTypeInfo.
     *
     * @param method   the method signature
     * @param typeInfo the JavaTypeInfo to register the method in
     */
    private void processMethodSignature(Swc4jAstTsMethodSignature method, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        processSignature(getPropertyName(method.getKey()), method.getParams(), method.getTypeAnn(),
                ConstantJavaType.ABBR_VOID, method.isOptional(), typeInfo);
    }

    /**
     * Processes a property signature and registers getter/setter methods in the JavaTypeInfo.
     *
     * @param prop     the property signature
     * @param typeInfo the JavaTypeInfo to register methods in
     */
    private void processPropertySignature(Swc4jAstTsPropertySignature prop, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        String propName = getPropertyName(prop.getKey());

        // Get type descriptor
        String descriptor = ConstantJavaType.LJAVA_LANG_OBJECT; // Default
        if (prop.getTypeAnn().isPresent()) {
            descriptor = compiler.getTypeResolver().mapTsTypeToDescriptor(prop.getTypeAnn().get().getTypeAnn());
        }

        // Register getter method
        String getterName = getGetterName(propName, descriptor);
        String getterDescriptor = "()" + descriptor;
        MethodInfo getterInfo = new MethodInfo(getterName, getterDescriptor, descriptor, false, false, true, MemberAccess.PUBLIC);
        addMethod(typeInfo, getterInfo, prop.isOptional());

        // Register setter method (if not readonly)
        if (!prop.isReadonly()) {
            String setterName = ConstantJavaMethod.METHOD_SET + StringUtils.capitalize(propName);
            String setterDescriptor = "(" + descriptor + ")V";
            MethodInfo setterInfo = new MethodInfo(setterName, setterDescriptor, ConstantJavaType.ABBR_VOID, false, false, true, MemberAccess.PUBLIC);
            addMethod(typeInfo, setterInfo, prop.isOptional());
        }
    }

    /**
     * Processes an explicit setter signature and registers it in the JavaTypeInfo.
     *
     * @param setter   the setter signature
     * @param typeInfo the JavaTypeInfo to register the method in
     */
    private void processSetterSignature(Swc4jAstTsSetterSignature setter, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        String propName = getPropertyName(setter.getKey());

        // Get type descriptor from parameter
        String descriptor = ConstantJavaType.LJAVA_LANG_OBJECT; // Default
        ISwc4jAstTsFnParam param = setter.getParam();
        if (param instanceof Swc4jAstBindingIdent bindingIdent) {
            if (bindingIdent.getTypeAnn().isPresent()) {
                descriptor = compiler.getTypeResolver().mapTsTypeToDescriptor(
                        bindingIdent.getTypeAnn().get().getTypeAnn());
            }
        }

        // Register setter method
        String setterName = ConstantJavaMethod.METHOD_SET + StringUtils.capitalize(propName);
        String setterDescriptor = "(" + descriptor + ")V";
        MethodInfo setterInfo = new MethodInfo(setterName, setterDescriptor, ConstantJavaType.ABBR_VOID, false, false, true, MemberAccess.PUBLIC);
        addMethod(typeInfo, setterInfo, false);
    }

    private void processSignature(
            String name,
            List<ISwc4jAstTsFnParam> params,
            Optional<Swc4jAstTsTypeAnn> typeAnn,
            String defaultReturnType,
            boolean isOptional,
            JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        StringBuilder descriptor = new StringBuilder("(");
        for (ISwc4jAstTsFnParam param : params) {
            descriptor.append(param instanceof Swc4jAstBindingIdent bindingIdent && bindingIdent.getTypeAnn().isPresent()
                    ? compiler.getTypeResolver().mapTsTypeToDescriptor(bindingIdent.getTypeAnn().get().getTypeAnn())
                    : ConstantJavaType.LJAVA_LANG_OBJECT);
        }
        String returnType = typeAnn.isPresent()
                ? compiler.getTypeResolver().mapTsTypeToDescriptor(typeAnn.get().getTypeAnn()) : defaultReturnType;
        addMethod(typeInfo, new MethodInfo(
                name, descriptor.append(')').append(returnType).toString(), returnType,
                false, false, true, MemberAccess.PUBLIC), isOptional);
    }

    /**
     * Register an interface with one method that is not optional, so that arrow functions can implement it.
     */
    private void registerFunctionalInterface(JavaTypeInfo typeInfo) {
        List<MethodInfo> methodInfos = new ArrayList<>();
        collectMethods(typeInfo, methodInfos);
        if (methodInfos.size() == 1) {
            MethodInfo methodInfo = methodInfos.get(0);
            compiler.getMemory().getScopedFunctionalInterfaceRegistry().register(typeInfo.getInternalName(),
                    methodInfo.methodName(), ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()), methodInfo.returnType());
        }
    }

    /**
     * Resolves a parent interface info from an expression.
     *
     * @param expr the expression representing the parent interface
     * @return the JavaTypeInfo for the parent, or null if cannot be resolved
     */
    private JavaTypeInfo resolveParentTypeInfo(ISwc4jAstExpr expr) {
        String qualifiedName = AstUtils.extractQualifiedName(expr);
        if (qualifiedName == null) {
            return null;
        }

        int lastDot = qualifiedName.lastIndexOf('.');
        String simpleName = lastDot >= 0 ? qualifiedName.substring(lastDot + 1) : qualifiedName;

        // First, try to resolve from the registry
        JavaTypeInfo existingInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolve(simpleName);
        if (existingInfo != null) {
            return existingInfo;
        }

        // For simple names, try to resolve from type alias registry
        if (lastDot < 0) {
            String resolvedName = compiler.getMemory().getScopedTypeAliasRegistry().resolve(simpleName);
            if (resolvedName != null) {
                qualifiedName = resolvedName;
                lastDot = qualifiedName.lastIndexOf('.');
            }
        }

        // Create a placeholder JavaTypeInfo for the parent
        String internalName = qualifiedName.replace('.', '/');
        String packageName = lastDot > 0 ? qualifiedName.substring(0, lastDot) : "";

        return new JavaTypeInfo(simpleName, packageName, internalName, JavaType.INTERFACE);
    }
}
